// The toolbox's tests: card captions, tool names and warnings that fit
// in every language, and what the tiles compare

use super::*;

/// Open Sans (COSMIC's interface font) advance widths, in thousandths
/// of the font size, of the characters the Tools texts use
const OPEN_SANS: &[(char, u16)] = &[
    (' ', 260),
    ('%', 823),
    ('\'', 221),
    ('(', 296),
    (')', 296),
    (',', 245),
    ('-', 322),
    ('.', 266),
    ('/', 367),
    ('0', 572),
    ('1', 572),
    ('2', 572),
    ('3', 572),
    ('4', 572),
    ('5', 572),
    ('6', 572),
    ('7', 572),
    ('8', 572),
    ('9', 572),
    (':', 266),
    (';', 266),
    ('?', 429),
    ('A', 633),
    ('B', 648),
    ('C', 631),
    ('D', 729),
    ('E', 556),
    ('F', 516),
    ('G', 728),
    ('H', 738),
    ('I', 279),
    ('J', 267),
    ('K', 614),
    ('L', 519),
    ('M', 903),
    ('N', 754),
    ('O', 779),
    ('P', 602),
    ('Q', 779),
    ('R', 618),
    ('S', 549),
    ('T', 553),
    ('U', 728),
    ('V', 595),
    ('W', 926),
    ('X', 577),
    ('Y', 560),
    ('Z', 571),
    ('a', 556),
    ('b', 613),
    ('c', 476),
    ('d', 613),
    ('e', 561),
    ('f', 339),
    ('g', 548),
    ('h', 614),
    ('i', 253),
    ('j', 253),
    ('k', 525),
    ('l', 253),
    ('m', 930),
    ('n', 614),
    ('o', 604),
    ('p', 613),
    ('q', 613),
    ('r', 408),
    ('s', 477),
    ('t', 353),
    ('u', 614),
    ('v', 501),
    ('w', 778),
    ('x', 524),
    ('y', 504),
    ('z', 468),
    ('{', 379),
    ('}', 379),
    ('«', 497),
    ('»', 497),
    ('¿', 429),
    ('À', 633),
    ('Ä', 633),
    ('É', 556),
    ('Ê', 556),
    ('Ó', 779),
    ('Ö', 779),
    ('Ú', 728),
    ('Ü', 728),
    ('ß', 622),
    ('à', 556),
    ('á', 556),
    ('ã', 556),
    ('ä', 556),
    ('ç', 476),
    ('è', 561),
    ('é', 561),
    ('ê', 561),
    ('í', 253),
    ('î', 253),
    ('ñ', 614),
    ('ò', 604),
    ('ó', 604),
    ('ô', 604),
    ('õ', 604),
    ('ö', 604),
    ('ù', 614),
    ('ú', 614),
    ('û', 614),
    ('ü', 614),
    ('œ', 942),
    ('’', 170),
    ('“', 350),
    ('”', 350),
    ('„', 405),
    ('…', 784),
];

/// A text's width in pixels at a size, a character missing from the
/// table counted as wide as the font size (wider than any letter)
fn width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| {
            OPEN_SANS
                .iter()
                .find(|(known, _)| *known == c)
                .map_or(1000, |(_, advance)| *advance)
        })
        .map(|advance| f32::from(advance) * size / 1000.0)
        .sum()
}

/// A text cut into lines of at most `room` px, word by word (a word
/// wider than the room alone on its line), as the cards wrap their
/// captions
fn lines(text: &str, size: f32, room: f32) -> usize {
    let mut lines = 0;
    let mut line = String::new();
    for word in text.split(' ') {
        let longer = if line.is_empty() {
            word.to_owned()
        } else {
            format!("{line} {word}")
        };
        if !line.is_empty() && width(&longer, size) > room {
            lines += 1;
            line = word.to_owned();
        } else {
            line = longer;
        }
    }
    lines + usize::from(!line.is_empty())
}

/// The room of a card's texts: four cards 12 px apart in the 880 px of
/// the toolbox, 16 px of padding on each side
const CARD_TEXT: f32 = (880.0 - 3.0 * 12.0) / 4.0 - 2.0 * 16.0;

/// The room of a row's name: three lists 12 px apart, the list's padding
/// and the row's on each side, its 28 px symbol and 12 px after it, then
/// 12 px and the 16 px chevron
const ROW_TEXT: f32 =
    (880.0 - 2.0 * 12.0) / 3.0 - 2.0 * 6.0 - 2.0 * 8.0 - 28.0 - 12.0 - 12.0 - 16.0;

/// Every caption a card can show fits on its two lines in every
/// language (12 px text; every tool's usual caption is checked, as any
/// may become a card). Captions with a value get a long example of it. A
/// new caption goes in this list.
#[test]
fn card_captions_fit() {
    let mut captions: Vec<(&str, &str)> = Tool::ALL
        .iter()
        .filter(|tool| **tool != Tool::Advanced)
        .map(|tool| (tool.texts().2, ""))
        .collect();
    captions.extend([
        ("Up to date", ""),
        ("Up to date, version {}", "F45.20261128.1"),
        ("Version of {}", "28 de fevereiro"),
        ("Last backup yesterday.", ""),
        ("Ready at the next restart.", ""),
        ("Updates are paused", ""),
        ("Update problem", ""),
        ("One device has an update.", ""),
        ("{} devices have an update.", "12"),
        ("The version could not be read.", ""),
        ("Not set up yet.", ""),
        ("Last backup today.", ""),
        ("Last backup {} days ago.", "99"),
        ("Almost full: {} free.", "999.9 MB"),
        ("{} free", "999.9 GB"),
        ("No printer added yet.", ""),
        ("Charging stops at 80 %.", ""),
        ("Off: charges to 100 %.", ""),
        ("None opens at startup yet.", ""),
        ("Dark theme", ""),
        ("Light theme", ""),
        ("Its driver waits for your OK.", ""),
        ("Installed and in use.", ""),
        ("The open driver is in use.", ""),
        ("Installed.", ""),
        ("1 app removed. Put it back?", ""),
        ("{} apps removed. Put them back?", "12"),
    ]);
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (text, value) in &captions {
            let shown = fill(in_catalog(catalog, text), value);
            let count = lines(&shown, 12.0, CARD_TEXT);
            if count > 2 {
                too_long.push(format!("{lang}: {shown} ({count} lines)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "card captions cut:\n{}",
        too_long.join("\n")
    );
}

/// Every tool's name fits on its one line in every language: on a card
/// (14 px, semibold: a little wider than the table's regular letters),
/// and in a row (14 px)
#[test]
fn tool_names_fit() {
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (_, tools) in GROUPS {
            for tool in *tools {
                let name = in_catalog(catalog, tool.title());
                let px = width(name, 14.0);
                if ESSENTIALS.contains(tool) && px * 1.05 > CARD_TEXT {
                    too_long.push(format!("{lang}: card {name} ({px:.0} px)"));
                }
                if px > ROW_TEXT {
                    too_long.push(format!("{lang}: row {name} ({px:.0} px)"));
                }
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "tool names cut:\n{}",
        too_long.join("\n")
    );
}

/// Every web app's caption fits on its one line in every language: a
/// tile is a third of the page (880 px, 16 px between tiles), less its
/// padding, symbol, mark and spaces: 170 px for the 12 px caption
#[test]
fn web_app_captions_fit() {
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (_, _, caption) in crate::webapps::SITES {
            let shown = in_catalog(catalog, caption);
            let px = width(shown, 12.0);
            if px > 170.0 {
                too_long.push(format!("{lang}: {shown} ({px:.0} px)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "web app captions cut:\n{}",
        too_long.join("\n")
    );
}

/// English, then the Tools catalogs (po/tools)
fn catalogs() -> Vec<(String, Vec<(String, String)>)> {
    let po = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("po/tools");
    let mut catalogs = vec![("en".to_owned(), Vec::new())];
    for entry in std::fs::read_dir(&po).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "po") {
            let lang = path.file_stem().unwrap().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(&path).unwrap();
            catalogs.push((lang, crate::i18n::parse_po(&text)));
        }
    }
    assert!(catalogs.len() > 1, "no catalog in {}", po.display());
    catalogs
}

fn in_catalog<'a>(catalog: &'a [(String, String)], text: &'a str) -> &'a str {
    catalog
        .iter()
        .find(|(id, _)| id == text)
        .map_or(text, |(_, translation)| translation.as_str())
}

/// The caption of a warning at the top of the toolbox fits on its one
/// line beside the card's two buttons, in every language: the card is
/// 720 px, its padding, symbol and spaces take 88 px, a button its label
/// (14 px text) and 32 px, and 8 px between them. A new warning goes in
/// this list, with its button.
#[test]
fn alert_captions_fit() {
    let alerts = [
        (
            "A copy every day on a USB drive, a disk, your network or online.",
            "",
            "Set up",
        ),
        ("Plug in the drive your copies go to.", "", "Open"),
        (
            "Free up space removes what is unused. Your files stay.",
            "",
            "Free up space",
        ),
        ("Open Update to see why.", "", "Open"),
        (
            "This computer stays on the version you chose, without updates.",
            "",
            "Open",
        ),
        (
            "New versions of the BIOS, SSD, dock… from their makers.",
            "",
            "Open",
        ),
        (
            "Allow it once, then follow the blue screen at the next restart.",
            "",
            "Open",
        ),
        ("Other disks tells which one, and why.", "", "Open"),
        ("Repair puts them back in one click.", "", "Repair"),
        ("Repair puts it back in one click.", "", "Repair"),
        (
            "It starts at the next restart. Nothing urgent.",
            "",
            "Restart",
        ),
        // Update, with its longest number or day
        ("Security fixes no longer arrive by themselves.", "", "Open"),
        (
            "The last check that went through was {} days ago.",
            "365",
            "Open",
        ),
        ("No check has gone through yet.", "", "Open"),
        (
            "Support for this version ended on {}.",
            "30 de septiembre",
            "Open",
        ),
        (
            "No newer version has reached this computer for {} weeks.",
            "52",
            "Open",
        ),
    ];
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        let button = |label: &str| width(in_catalog(catalog, label), 14.0) + 32.0;
        for (caption, value, label) in alerts {
            let shown = fill(in_catalog(catalog, caption), value);
            let room = 720.0 - 88.0 - button(label) - 8.0 - button("Later");
            let px = width(&shown, 12.0);
            if px > room {
                too_long.push(format!("{lang}: {shown} ({px:.0} px of {room:.0})"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "warning captions cut:\n{}",
        too_long.join("\n")
    );
}

/// The toolbox is drawn again after reading its facts only when a tile
/// would say something else: not for the few bytes the disk gains or
/// loses all the time
#[test]
fn facts_compare_as_the_tiles_show_them() {
    let facts = |free: u64, backup: u64| Facts {
        backup: Some(Backup::Last(backup)),
        disk: Some(Disk {
            total: 500_000_000_000,
            used: 500_000_000_000 - free,
            free,
        }),
    };
    assert_eq!(facts(120_000_000_000, 1), facts(120_000_004_096, 1));
    assert_ne!(facts(120_000_000_000, 1), facts(110_000_000_000, 1));
    assert_ne!(facts(120_000_000_000, 1), facts(120_000_000_000, 2));
    // Almost full: the tile warns
    assert_ne!(facts(51_000_000_000, 1), facts(49_000_000_000, 1));
}
