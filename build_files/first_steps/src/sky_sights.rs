// Tonight's sky: the sights of the observation notebook, what each looks
// like and two sentences about it, for children and their parents. No
// season in the words: they are read south of the equator too. A sight's
// id is what the notebook keeps: it never changes.

use crate::sky_astro::Planet;

/// The notebook's tabs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    MoonAndPlanets,
    Stars,
    Constellations,
    Special,
}

pub const TABS: [Tab; 4] = [
    Tab::MoonAndPlanets,
    Tab::Stars,
    Tab::Constellations,
    Tab::Special,
];

/// The Moon's look, by its lit part
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Crescent,
    Half,
    Gibbous,
    Full,
}

/// What a sight is, and so when it can be seen (sky_tonight.rs)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Moon(Phase),
    /// The dark part of a thin crescent, lit by the Earth
    Earthshine,
    Planet(Planet),
    /// A star by its Bright Star number
    Star(u32),
    /// A constellation by its abbreviation (figures.txt)
    Constellation(&'static str),
    /// A cluster seen in town: right ascension, declination
    Cluster(f64, f64),
    /// A nebula or a galaxy, only under a dark sky: where, and how high
    Faint(f64, f64, f64),
    MilkyWay,
    /// Vega, Deneb and Altair
    Triangle,
    /// A meteor shower: the Sun's longitude at its peak, its radiant
    Shower(f64, f64, f64),
    /// The Moon within a few degrees of a planet
    MoonNearPlanet,
}

pub struct Sight {
    pub id: &'static str,
    pub tab: Tab,
    pub kind: Kind,
    pub name: &'static str,
    /// What to look for (empty: the name says it)
    pub look: &'static str,
    pub about: &'static str,
    /// The constellation drawn in its dialog, the sight ringed there
    pub figure: Option<&'static str>,
}

const fn sight(
    id: &'static str,
    tab: Tab,
    kind: Kind,
    name: &'static str,
    look: &'static str,
    about: &'static str,
    figure: Option<&'static str>,
) -> Sight {
    Sight {
        id,
        tab,
        kind,
        name,
        look,
        about,
        figure,
    }
}

const SHOOTING: &str = "Shooting stars, at their best tonight.";

use Kind::*;
use Tab::*;

pub const SIGHTS: &[Sight] = &[
    sight(
        "moon-crescent",
        MoonAndPlanets,
        Moon(Phase::Crescent),
        "The crescent Moon",
        "A thin curve of light.",
        "In the days after the new Moon, the Sun lights only the edge of the side we see. Each evening the crescent is a little thicker.",
        None,
    ),
    sight(
        "moon-half",
        MoonAndPlanets,
        Moon(Phase::Half),
        "The half Moon",
        "Half of the disc, cut by a straight line.",
        "About a week after the new Moon, half of the disc we see is lit. Along the straight edge, the craters cast long shadows.",
        None,
    ),
    sight(
        "moon-gibbous",
        MoonAndPlanets,
        Moon(Phase::Gibbous),
        "The gibbous Moon",
        "Almost round, one edge still in shadow.",
        "Between the half Moon and the full Moon, the lit part grows every evening. Gibbous means bulging.",
        None,
    ),
    sight(
        "moon-full",
        MoonAndPlanets,
        Moon(Phase::Full),
        "The full Moon",
        "A whole bright disc.",
        "The Moon is opposite the Sun, so we see all of its lit side. It rises when the Sun sets and stays up all night.",
        None,
    ),
    sight(
        "earthshine",
        MoonAndPlanets,
        Earthshine,
        "Earthshine",
        "The dark part of the crescent glows faintly.",
        "The dark part of a thin crescent is not black: it is lit by sunlight that bounced off the Earth.",
        None,
    ),
    sight(
        "mercury",
        MoonAndPlanets,
        Planet(Planet::Mercury),
        "Mercury",
        "A small point, low where the Sun has set.",
        "The planet closest to the Sun never strays far from it. It shows only a few weeks a year, low in the twilight.",
        None,
    ),
    sight(
        "venus",
        MoonAndPlanets,
        Planet(Planet::Venus),
        "Venus",
        "The brightest point of the sky after the Moon.",
        "Venus is wrapped in clouds that send back the sunlight. People call it the evening star, yet it is a planet about as big as the Earth.",
        None,
    ),
    sight(
        "mars",
        MoonAndPlanets,
        Planet(Planet::Mars),
        "Mars",
        "An orange point that does not twinkle.",
        "The red planet owes its color to rusty dust. It grows much brighter about every two years, when the Earth passes close to it.",
        None,
    ),
    sight(
        "jupiter",
        MoonAndPlanets,
        Planet(Planet::Jupiter),
        "Jupiter",
        "A very bright, steady, cream-white point.",
        "The biggest planet: more than a thousand Earths would fit inside. Binoculars held steady show up to four of its moons, in a line.",
        None,
    ),
    sight(
        "saturn",
        MoonAndPlanets,
        Planet(Planet::Saturn),
        "Saturn",
        "A golden point that does not twinkle.",
        "The planet with the rings. They cannot be seen with the naked eye: a small telescope is enough to show them.",
        None,
    ),
    sight(
        "polaris",
        Stars,
        Star(424),
        "Polaris, the North Star",
        "Not the brightest, but it never moves.",
        "Polaris sits almost exactly above the Earth’s North Pole, so the whole sky turns around it. Find it and you know where north is.",
        Some("UMi"),
    ),
    sight(
        "sirius",
        Stars,
        Star(2491),
        "Sirius",
        "The brightest star of the night.",
        "Sirius is a neighbor: its light takes less than nine years to reach us. Low in the sky, it flashes red, blue and white.",
        Some("CMa"),
    ),
    sight(
        "arcturus",
        Stars,
        Star(5340),
        "Arcturus",
        "A bright orange star.",
        "Follow the curve of the Great Bear’s tail and you arrive at Arcturus. It is a giant star, much bigger than the Sun.",
        Some("Boo"),
    ),
    sight(
        "vega",
        Stars,
        Star(7001),
        "Vega",
        "A brilliant blue-white star.",
        "Vega is one corner of the Summer Triangle. In about twelve thousand years it will be the North Star, in place of Polaris.",
        Some("Lyr"),
    ),
    sight(
        "capella",
        Stars,
        Star(1708),
        "Capella",
        "A bright yellow star.",
        "Capella looks like one star, but it is four suns that turn around one another. Its light takes 43 years to reach us.",
        Some("Aur"),
    ),
    sight(
        "rigel",
        Stars,
        Star(1713),
        "Rigel",
        "A blue-white star, the foot of Orion.",
        "Rigel is a blue supergiant that shines like tens of thousands of Suns. It marks Orion’s foot, across from red Betelgeuse.",
        Some("Ori"),
    ),
    sight(
        "betelgeuse",
        Stars,
        Star(2061),
        "Betelgeuse",
        "An orange-red star, the shoulder of Orion.",
        "Betelgeuse is a red supergiant, so big that it would swallow the orbit of Mars. One day it will explode as a supernova.",
        Some("Ori"),
    ),
    sight(
        "procyon",
        Stars,
        Star(2943),
        "Procyon",
        "A bright white star, alone near Orion.",
        "Procyon is the star of the Little Dog. With Sirius and Betelgeuse it draws a big triangle with almost equal sides.",
        Some("CMi"),
    ),
    sight(
        "aldebaran",
        Stars,
        Star(1457),
        "Aldebaran",
        "An orange star, the eye of the Bull.",
        "Aldebaran is a giant star at the end of a V of fainter stars. Its name means the follower: it follows the Pleiades across the sky.",
        Some("Tau"),
    ),
    sight(
        "altair",
        Stars,
        Star(7557),
        "Altair",
        "A bright white star between two fainter ones.",
        "Altair spins so fast, one turn in about nine hours, that it is flattened like a squashed ball. It is one corner of the Summer Triangle.",
        Some("Aql"),
    ),
    sight(
        "deneb",
        Stars,
        Star(7924),
        "Deneb",
        "The tail of the Swan, at the top of a big cross.",
        "Deneb is one of the most distant stars seen with the naked eye, well over a thousand light-years away. It still looks bright: it shines like tens of thousands of Suns.",
        Some("Cyg"),
    ),
    sight(
        "spica",
        Stars,
        Star(5056),
        "Spica",
        "A blue-white star, alone in its part of the sky.",
        "Follow the curve of the Great Bear’s tail to Arcturus, then keep going: the next bright star is Spica, the ear of wheat in the Maiden’s hand.",
        Some("Vir"),
    ),
    sight(
        "antares",
        Stars,
        Star(6134),
        "Antares",
        "A red star, the heart of the Scorpion.",
        "Its name means rival of Mars, because of its color. Antares is a red supergiant, hundreds of times wider than the Sun.",
        Some("Sco"),
    ),
    sight(
        "regulus",
        Stars,
        Star(3982),
        "Regulus",
        "The star at the foot of a backwards question mark.",
        "Regulus is the heart of the Lion. Its name means little king.",
        Some("Leo"),
    ),
    sight(
        "pollux",
        Stars,
        Star(2990),
        "Pollux",
        "The brighter of the Twins, slightly orange.",
        "Pollux is one of the two heads of the Twins. A planet heavier than Jupiter turns around it.",
        Some("Gem"),
    ),
    sight(
        "castor",
        Stars,
        Star(2891),
        "Castor",
        "The white star next to Pollux.",
        "Castor is the other head of the Twins. It looks like one star, but it is six suns held together.",
        Some("Gem"),
    ),
    sight(
        "fomalhaut",
        Stars,
        Star(8728),
        "Fomalhaut",
        "A lonely bright star in an empty part of the sky.",
        "Fomalhaut is the mouth of the Southern Fish. It is a young star, surrounded by a huge ring of dust.",
        None,
    ),
    sight(
        "mizar",
        Stars,
        Star(5054),
        "Mizar and Alcor",
        "Two stars very close together, in the Great Bear’s tail.",
        "An old eyesight test: next to Mizar, the middle star of the tail, can you see little Alcor?",
        Some("UMa"),
    ),
    sight(
        "canopus",
        Stars,
        Star(2326),
        "Canopus",
        "The second brightest star of the night.",
        "Canopus is a giant white star. Space probes use it to find their way, because it is bright and far from the path of the planets.",
        None,
    ),
    sight(
        "alpha-centauri",
        Stars,
        Star(5459),
        "Alpha Centauri",
        "A very bright star, one of the two Pointers.",
        "The closest stars to the Sun: their light takes a little more than four years to reach us. With its neighbor Beta, it points to the Southern Cross.",
        Some("Cen"),
    ),
    sight(
        "achernar",
        Stars,
        Star(472),
        "Achernar",
        "A bright blue-white star, far from the others.",
        "Its name means the end of the river: it closes the long constellation of the River. It spins so fast that it is one of the flattest stars we know.",
        None,
    ),
    sight(
        "acrux",
        Stars,
        Star(4730),
        "Acrux",
        "The foot of the Southern Cross.",
        "Acrux is the brightest star of the Southern Cross. A telescope shows that it is several blue suns very close together.",
        Some("Cru"),
    ),
    sight(
        "UMi",
        Constellations,
        Constellation("UMi"),
        "The Little Bear",
        "",
        "Seven stars, with Polaris at the tip of the tail. All night, the Little Bear turns around Polaris like the hand of a clock.",
        Some("UMi"),
    ),
    sight(
        "UMa",
        Constellations,
        Constellation("UMa"),
        "The Great Bear",
        "",
        "Its seven brightest stars draw a saucepan, the Big Dipper. The two stars at the end of the pan point to Polaris.",
        Some("UMa"),
    ),
    sight(
        "Cas",
        Constellations,
        Constellation("Cas"),
        "Cassiopeia",
        "",
        "Five stars that draw a W, or an M, depending on the hour. It faces the Great Bear, on the other side of Polaris.",
        Some("Cas"),
    ),
    sight(
        "Ori",
        Constellations,
        Constellation("Ori"),
        "Orion",
        "",
        "A hunter drawn by four bright stars, with three stars in a row for his belt. Below the belt hangs his sword, where the Orion Nebula glows.",
        Some("Ori"),
    ),
    sight(
        "Tau",
        Constellations,
        Constellation("Tau"),
        "The Bull",
        "",
        "A V of stars for the head, with orange Aldebaran for the eye, and two long horns. The Pleiades ride on its back. Star maps call it Taurus.",
        Some("Tau"),
    ),
    sight(
        "Gem",
        Constellations,
        Constellation("Gem"),
        "The Twins",
        "",
        "Two bright stars side by side, Castor and Pollux: the heads of twin brothers who stand shoulder to shoulder. Star maps call them Gemini.",
        Some("Gem"),
    ),
    sight(
        "CMa",
        Constellations,
        Constellation("CMa"),
        "The Great Dog",
        "",
        "Orion’s dog, with Sirius, the brightest star of the night, on its chest. Orion’s belt points to it. Star maps call it Canis Major.",
        Some("CMa"),
    ),
    sight(
        "Aur",
        Constellations,
        Constellation("Aur"),
        "The Charioteer",
        "",
        "A big ring of stars, with yellow Capella the brightest. Star maps call it Auriga.",
        Some("Aur"),
    ),
    sight(
        "Leo",
        Constellations,
        Constellation("Leo"),
        "The Lion",
        "",
        "A backwards question mark draws the mane, with Regulus at its foot. A triangle of stars, further on, is the back and the tail.",
        Some("Leo"),
    ),
    sight(
        "Cnc",
        Constellations,
        Constellation("Cnc"),
        "The Crab",
        "",
        "A faint constellation between the Twins and the Lion: it needs a dark sky. At its heart, a small cloud of stars is called the Beehive. Star maps call it Cancer.",
        Some("Cnc"),
    ),
    sight(
        "Vir",
        Constellations,
        Constellation("Vir"),
        "The Maiden",
        "",
        "A big, faint figure that holds an ear of wheat: the bright star Spica. Star maps call it Virgo.",
        Some("Vir"),
    ),
    sight(
        "Boo",
        Constellations,
        Constellation("Boo"),
        "The Herdsman",
        "",
        "A kite of stars that rises from orange Arcturus. The Herdsman follows the Great Bear around the pole. Star maps call it Boötes.",
        Some("Boo"),
    ),
    sight(
        "Cyg",
        Constellations,
        Constellation("Cyg"),
        "The Swan",
        "",
        "A big cross: a swan flying along the Milky Way, its long neck stretched out, with Deneb for the tail. Star maps call it Cygnus.",
        Some("Cyg"),
    ),
    sight(
        "Lyr",
        Constellations,
        Constellation("Lyr"),
        "The Lyre",
        "",
        "A small diamond of stars hanging from brilliant Vega. The lyre is a little harp from ancient Greece. Star maps call it Lyra.",
        Some("Lyr"),
    ),
    sight(
        "Aql",
        Constellations,
        Constellation("Aql"),
        "The Eagle",
        "",
        "Bright Altair, between two fainter stars, is the head of an eagle that flies along the Milky Way. Star maps call it Aquila.",
        Some("Aql"),
    ),
    sight(
        "Sco",
        Constellations,
        Constellation("Sco"),
        "The Scorpion",
        "",
        "One of the few constellations that looks like its name: claws, a red heart, Antares, and a long curled tail with a sting. Star maps call it Scorpius.",
        Some("Sco"),
    ),
    sight(
        "Sgr",
        Constellations,
        Constellation("Sgr"),
        "The Archer",
        "",
        "Its brightest stars draw a teapot. The center of our galaxy hides behind it, in the thickest part of the Milky Way. Star maps call it Sagittarius.",
        Some("Sgr"),
    ),
    sight(
        "Lib",
        Constellations,
        Constellation("Lib"),
        "The Scales",
        "",
        "Two stars for the beam and two for the pans, between the Maiden and the Scorpion. Star maps call it Libra.",
        Some("Lib"),
    ),
    sight(
        "Peg",
        Constellations,
        Constellation("Peg"),
        "Pegasus",
        "",
        "A big square of four stars is the body of the winged horse. It flies upside down, the neck and the legs stretching from the corners.",
        Some("Peg"),
    ),
    sight(
        "And",
        Constellations,
        Constellation("And"),
        "Andromeda",
        "",
        "A line of stars that leaves a corner of the square of Pegasus. Above its middle, a dark sky shows the Andromeda Galaxy.",
        Some("And"),
    ),
    sight(
        "Per",
        Constellations,
        Constellation("Per"),
        "Perseus",
        "",
        "A hero drawn along the Milky Way, between Cassiopeia and the Bull. One of its stars, Algol, fades for a few hours every three days.",
        Some("Per"),
    ),
    sight(
        "Ari",
        Constellations,
        Constellation("Ari"),
        "The Ram",
        "",
        "Three stars in a bent line, small but easy to spot between the Pleiades and Pegasus. Star maps call it Aries.",
        Some("Ari"),
    ),
    sight(
        "Psc",
        Constellations,
        Constellation("Psc"),
        "The Fishes",
        "",
        "Two fishes tied by a long ribbon of faint stars: it needs a dark sky. Star maps call it Pisces.",
        Some("Psc"),
    ),
    sight(
        "Aqr",
        Constellations,
        Constellation("Aqr"),
        "The Water Bearer",
        "",
        "A faint figure that pours water from a jar, a small Y of four stars. Star maps call it Aquarius.",
        Some("Aqr"),
    ),
    sight(
        "Cap",
        Constellations,
        Constellation("Cap"),
        "The Sea Goat",
        "",
        "A big, faint triangle of stars, like a smile. Half goat, half fish: one of the oldest constellations. Star maps call it Capricornus.",
        Some("Cap"),
    ),
    sight(
        "Cru",
        Constellations,
        Constellation("Cru"),
        "The Southern Cross",
        "",
        "Four bright stars in a cross, the smallest of all the constellations. Its long bar points to the south pole of the sky. Star maps call it Crux.",
        Some("Cru"),
    ),
    sight(
        "Cen",
        Constellations,
        Constellation("Cen"),
        "The Centaur",
        "",
        "Half man, half horse. Its two brightest stars, the Pointers, show the way to the Southern Cross. Star maps call it Centaurus.",
        Some("Cen"),
    ),
    sight(
        "pleiades",
        Special,
        Cluster(56.75, 24.12),
        "The Pleiades",
        "A tiny cluster of stars, like a small saucepan.",
        "A family of young blue stars born together. Most people count six of them: how many can you see?",
        Some("Tau"),
    ),
    sight(
        "hyades",
        Special,
        Cluster(66.75, 15.87),
        "The Hyades",
        "A V of stars around Aldebaran.",
        "The closest cluster of stars to the Sun. It draws the head of the Bull. Aldebaran is not part of it: it is much closer.",
        Some("Tau"),
    ),
    sight(
        "orion-nebula",
        Special,
        Faint(83.82, -5.39, 20.0),
        "The Orion Nebula",
        "A small misty patch in Orion’s sword.",
        "A cloud of gas where stars are being born right now. Binoculars show it well.",
        Some("Ori"),
    ),
    sight(
        "andromeda-galaxy",
        Special,
        Faint(10.68, 41.27, 40.0),
        "The Andromeda Galaxy",
        "A faint, long misty patch: it needs a dark sky.",
        "One of the most distant things you can see without a telescope: another galaxy, with hundreds of billions of suns. Its light traveled two and a half million years.",
        Some("And"),
    ),
    sight(
        "milky-way",
        Special,
        MilkyWay,
        "The Milky Way",
        "A pale band of light across the sky, far from the lamps.",
        "Our own galaxy, seen from the inside. Its glow is the light of billions of stars too far away to be seen one by one.",
        None,
    ),
    sight(
        "summer-triangle",
        Special,
        Triangle,
        "The Summer Triangle",
        "Three bright stars in a big triangle.",
        "Vega, Deneb and Altair are the brightest stars of three constellations: the Lyre, the Swan and the Eagle.",
        None,
    ),
    sight(
        "magellanic-cloud",
        Special,
        Faint(80.89, -69.76, 25.0),
        "The Large Magellanic Cloud",
        "A pale patch, like a piece torn off the Milky Way.",
        "A small galaxy that keeps ours company. It is named after Magellan, whose crew described it on their voyage around the world.",
        None,
    ),
    sight(
        "quadrantids",
        Special,
        Shower(283.15, 230.0, 49.0),
        "The Quadrantids",
        SHOOTING,
        "Every year at the start of January, the Earth crosses a trail of dust. The shooting stars seem to come from a point near the Great Bear’s tail.",
        None,
    ),
    sight(
        "lyrids",
        Special,
        Shower(32.32, 271.0, 34.0),
        "The Lyrids",
        SHOOTING,
        "Every year around April 22, the Earth crosses the dust left by a comet. The shooting stars seem to come from the Lyre.",
        Some("Lyr"),
    ),
    sight(
        "eta-aquariids",
        Special,
        Shower(45.5, 338.0, -1.0),
        "The Eta Aquariids",
        SHOOTING,
        "Every year at the start of May, the Earth crosses dust left by Halley’s Comet. The shooting stars seem to come from the Water Bearer.",
        Some("Aqr"),
    ),
    sight(
        "perseids",
        Special,
        Shower(140.0, 48.0, 58.0),
        "The Perseids",
        SHOOTING,
        "Every year around August 12, the Earth crosses the dust left by a comet. Each grain burns up in the air as a shooting star that seems to come from Perseus.",
        Some("Per"),
    ),
    sight(
        "orionids",
        Special,
        Shower(208.0, 95.0, 16.0),
        "The Orionids",
        SHOOTING,
        "Every year around October 21, the Earth crosses dust left by Halley’s Comet. The shooting stars seem to come from Orion.",
        Some("Ori"),
    ),
    sight(
        "leonids",
        Special,
        Shower(235.27, 152.0, 22.0),
        "The Leonids",
        SHOOTING,
        "Every year around November 17, the Earth crosses the dust left by a comet. The shooting stars seem to come from the Lion.",
        Some("Leo"),
    ),
    sight(
        "geminids",
        Special,
        Shower(262.2, 112.0, 33.0),
        "The Geminids",
        SHOOTING,
        "Every year around December 14, the Earth crosses the dust left by an asteroid. It is one of the richest showers of the year, and the shooting stars seem to come from the Twins.",
        Some("Gem"),
    ),
    sight(
        "moon-near-planet",
        Special,
        MoonNearPlanet,
        "The Moon next to a planet",
        "The two brightest lights of the evening, side by side.",
        "The Moon goes around the sky in a month and passes each planet on its way. They only look close: the planet is more than a hundred times further away.",
        None,
    ),
];

/// A sight by its id
pub fn by_id(id: &str) -> Option<&'static Sight> {
    SIGHTS.iter().find(|sight| sight.id == id)
}

/// The texts of the sights, for the translations' check
pub fn texts() -> Vec<&'static str> {
    let mut texts = Vec::new();
    for sight in SIGHTS {
        for text in [sight.name, sight.look, sight.about] {
            if !text.is_empty() && !texts.contains(&text) {
                texts.push(text);
            }
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_tabs() {
        for (n, sight) in SIGHTS.iter().enumerate() {
            assert!(
                SIGHTS[..n].iter().all(|other| other.id != sight.id),
                "{} twice",
                sight.id
            );
            match sight.kind {
                Moon(_) | Earthshine | Planet(_) => assert_eq!(sight.tab, MoonAndPlanets),
                Star(_) => assert_eq!(sight.tab, Stars),
                Constellation(name) => {
                    assert_eq!(sight.tab, Constellations);
                    assert_eq!(name, sight.id);
                    assert_eq!(sight.figure, Some(name));
                }
                _ => assert_eq!(sight.tab, Special),
            }
            assert!(sight.about.len() <= 200, "{} is long", sight.id);
        }
        assert_eq!(SIGHTS.len(), 74);
    }
}
