// Tests of the apps: how wide a text is drawn, and the catalogs it is
// translated in, to check that a label fits its room in every language

/// Open Sans (COSMIC's interface font) advance widths, in thousandths
/// of the font size, of the characters the apps' texts use
const OPEN_SANS: &[(char, u16)] = &[
    (' ', 260),
    ('\u{a0}', 260),
    ('"', 401),
    ('%', 823),
    ('\'', 221),
    ('(', 296),
    (')', 296),
    ('+', 572),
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
    ('=', 572),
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
    ('[', 329),
    ('\\', 367),
    (']', 329),
    ('_', 448),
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
    ('·', 266),
    ('»', 497),
    ('¿', 429),
    ('À', 633),
    ('Ä', 633),
    ('É', 556),
    ('Ê', 556),
    ('Ë', 556),
    ('Ï', 279),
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
    ('ë', 561),
    ('í', 253),
    ('î', 253),
    ('ï', 253),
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
    ('Ą', 633),
    ('ą', 556),
    ('Ć', 631),
    ('ć', 476),
    ('Ę', 556),
    ('ę', 561),
    ('Ł', 523),
    ('ł', 261),
    ('Ń', 754),
    ('ń', 614),
    ('œ', 942),
    ('Ś', 549),
    ('ś', 477),
    ('Ź', 571),
    ('ź', 468),
    ('Ż', 571),
    ('ż', 468),
    ('–', 500),
    ('‘', 170),
    ('’', 170),
    ('“', 350),
    ('”', 350),
    ('„', 405),
    ('…', 784),
];

/// A text's width in pixels at a size, a character missing from the
/// table counted as wide as the font size (wider than any letter)
pub(crate) fn width(text: &str, size: f32) -> f32 {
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

/// English, then each language of a program's catalogs (po/tools,
/// po/parental): its texts and their translations
pub(crate) fn catalogs(folder: &str) -> Vec<(String, Vec<(String, String)>)> {
    let po = std::path::Path::new(sterenn_apps::WORKSPACE).join(folder);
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

/// A text as a catalog translates it (English: as it is, without its
/// context, see i18n::tr); the longest of its forms, for a counted text
pub(crate) fn in_catalog<'a>(catalog: &'a [(String, String)], text: &'a str) -> &'a str {
    catalog
        .iter()
        .filter(|(id, _)| id == text)
        .map(|(_, translation)| translation.as_str())
        .max_by_key(|translation| translation.chars().count())
        .unwrap_or(crate::i18n::without_context(text))
}
