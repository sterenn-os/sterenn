// Translations shared by Sterenn OS's apps (the tours, Control Center with
// its Updates page, Parental controls and its service, Tonight's sky,
// Capsule of the day, Downloads and its engine): gettext PO files read at
// build time, one catalog per program. A program says which one is its own first thing (`init`); until
// then, and for a language without a translation, a text stays in English.
// A text that says how many of something there are has a form per count
// (`tr_n`, msgid_plural in the PO files).

use std::sync::OnceLock;

/// A language the apps speak, and what writing it takes beyond its
/// catalogs. To add one: its code in po/LINGUAS, a line here and in
/// `catalog!`, then tests/check-languages.py lists what else needs it.
pub struct Language {
    /// As in po/LINGUAS and the names of the PO files: "fr", "pt_BR" (a
    /// regional variant, also used for the other variants of its language
    /// when they have no file of their own)
    pub code: &'static str,
    /// Its folder on the website
    pub site: &'static str,
    /// The form a count takes among a counted text's translations
    /// (msgstr[0], msgstr[1]...): the Plural-Forms of its PO files
    plural: fn(u64) -> usize,
    /// How many forms a counted text has
    pub forms: usize,
    /// The same rule as its PO files' header says it
    plural_forms: &'static str,
    /// The days of the week start with a small letter in a sentence
    /// (mardi, martes), not in German or English
    pub small_days: bool,
    /// Its nouns keep their capital letter in a sentence (German, with the
    /// polite "Ihre")
    pub capital_nouns: bool,
}

/// Every language but English, in the order of po/LINGUAS
pub const LANGUAGES: &[Language] = &[
    Language {
        code: "de",
        site: "de/",
        plural: one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n != 1);",
        small_days: false,
        capital_nouns: true,
    },
    Language {
        code: "es",
        site: "es/",
        plural: one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n != 1);",
        small_days: true,
        capital_nouns: false,
    },
    Language {
        code: "fr",
        site: "fr/",
        plural: zero_one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n > 1);",
        small_days: true,
        capital_nouns: false,
    },
    Language {
        code: "it",
        site: "it/",
        plural: one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n != 1);",
        small_days: true,
        capital_nouns: false,
    },
    Language {
        code: "nl",
        site: "nl/",
        plural: one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n != 1);",
        small_days: true,
        capital_nouns: false,
    },
    Language {
        code: "pl",
        site: "pl/",
        plural: polish,
        forms: 3,
        plural_forms: "nplurals=3; plural=(n == 1 ? 0 : n % 10 >= 2 && n % 10 <= 4 && (n % 100 < 10 || n % 100 >= 20) ? 1 : 2);",
        small_days: true,
        capital_nouns: false,
    },
    Language {
        code: "pt_BR",
        site: "pt-br/",
        // (0 estrelas: zero takes the plural, as its translations always
        // had it)
        plural: one_other,
        forms: 2,
        plural_forms: "nplurals=2; plural=(n != 1);",
        small_days: true,
        capital_nouns: false,
    },
];

/// 1 apart (n != 1): English, German, Spanish, Italian, Dutch, Brazilian
/// Portuguese
fn one_other(n: u64) -> usize {
    usize::from(n != 1)
}

/// 0 and 1 together (n > 1): French
fn zero_one_other(n: u64) -> usize {
    usize::from(n > 1)
}

/// Polish: 1 plik, 2-4 pliki (but 12-14 plików, 22 pliki), 5 plików
fn polish(n: u64) -> usize {
    if n == 1 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

/// The PO files of a program's catalog, one per language of LANGUAGES
macro_rules! catalog {
    ($dir:literal) => {
        &[
            ("de", include_str!(concat!("../", $dir, "de.po"))),
            ("es", include_str!(concat!("../", $dir, "es.po"))),
            ("fr", include_str!(concat!("../", $dir, "fr.po"))),
            ("it", include_str!(concat!("../", $dir, "it.po"))),
            ("nl", include_str!(concat!("../", $dir, "nl.po"))),
            ("pl", include_str!(concat!("../", $dir, "pl.po"))),
            ("pt_BR", include_str!(concat!("../", $dir, "pt_BR.po"))),
        ]
    };
}

/// The translations of a program
pub struct Catalog {
    /// (code, PO file contents), one per language of LANGUAGES
    pub languages: &'static [(&'static str, &'static str)],
    /// Contents of its .pot file, the list of English texts
    pub template: &'static str,
    /// Where they are, for the messages of `check`
    pub po_dir: &'static str,
    pub template_name: &'static str,
}

/// The tours (sterenn-tour): copies of po/sterenn-tour.pot
pub static TOUR: Catalog = Catalog {
    languages: catalog!("po/"),
    template: include_str!("../po/sterenn-tour.pot"),
    po_dir: "po",
    template_name: "sterenn-tour.pot",
};

/// Control Center (sterenn-tools)
pub static TOOLS: Catalog = Catalog {
    languages: catalog!("po/tools/"),
    template: include_str!("../po/tools/sterenn-tools.pot"),
    po_dir: "po/tools",
    template_name: "sterenn-tools.pot",
};

/// Parental controls: the app, and its service for the texts of the login
/// check
pub static PARENTAL: Catalog = Catalog {
    languages: catalog!("po/parental/"),
    template: include_str!("../po/parental/sterenn-parental-controls.pot"),
    po_dir: "po/parental",
    template_name: "sterenn-parental-controls.pot",
};

/// Tonight's sky (sterenn-sky): a catalog of its own, so that the app can
/// leave the image one day
pub static SKY: Catalog = Catalog {
    languages: catalog!("po/sky/"),
    template: include_str!("../po/sky/sterenn-sky.pot"),
    po_dir: "po/sky",
    template_name: "sterenn-sky.pot",
};

/// Capsule of the day (sterenn-capsule), with the titles and texts of its
/// capsules: a catalog of its own too
pub static CAPSULE: Catalog = Catalog {
    languages: catalog!("po/capsule/"),
    template: include_str!("../po/capsule/sterenn-capsule.pot"),
    po_dir: "po/capsule",
    template_name: "sterenn-capsule.pot",
};

/// Downloads: the window (sterenn-downloads) and its engine's
/// notifications (sterenn-downloads-engine)
pub static DOWNLOADS: Catalog = Catalog {
    languages: catalog!("po/downloads/"),
    template: include_str!("../po/downloads/sterenn-downloads.pot"),
    po_dir: "po/downloads",
    template_name: "sterenn-downloads.pot",
};

/// The catalog of the program that runs
static CATALOG: OnceLock<&'static Catalog> = OnceLock::new();

/// Says which catalog is the program's: called once, first thing in main()
pub fn init(catalog: &'static Catalog) {
    let _ = CATALOG.set(catalog);
}

/// A text of a PO file and its translation: one form, or one per count
/// for a counted text (msgid_plural)
#[derive(Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    /// The English for more than one, for a counted text
    pub plural: Option<String>,
    /// msgstr, or msgstr[0], msgstr[1]... (empty: not translated)
    pub forms: Vec<String>,
}

/// The texts of a PO file, without the header. Only what our files use:
/// msgid, msgid_plural, msgstr and msgstr[N] strings, on one or more lines,
/// with \" \\ and \n escapes.
pub fn entries(po: &str) -> Vec<Entry> {
    fn unquote(line: &str) -> Option<String> {
        let inner = line.trim().strip_prefix('"')?.strip_suffix('"')?;
        let mut out = String::new();
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some(other) => out.push(other),
                    None => {}
                }
            } else {
                out.push(c);
            }
        }
        Some(out)
    }
    // The string a line continues: the id, the plural, or a form
    enum At {
        Id,
        Plural,
        Form,
    }
    let mut entries = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut at = At::Id;
    let mut flush = |entry: &mut Option<Entry>| {
        if let Some(entry) = entry.take()
            && !entry.id.is_empty()
            && !entry.forms.is_empty()
        {
            entries.push(entry);
        }
    };
    for line in po.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut entry);
            entry = unquote(rest).map(|id| Entry {
                id,
                plural: None,
                forms: Vec::new(),
            });
            at = At::Id;
        } else if let Some(rest) = line.strip_prefix("msgid_plural ") {
            if let Some(entry) = entry.as_mut() {
                entry.plural = unquote(rest);
            }
            at = At::Plural;
        } else if let Some(rest) = line.strip_prefix("msgstr") {
            // msgstr "...", or msgstr[N] "..." in the order of N
            let rest = rest.split_once(' ').map_or("", |(_, text)| text);
            if let (Some(entry), Some(text)) = (entry.as_mut(), unquote(rest)) {
                entry.forms.push(text);
            }
            at = At::Form;
        } else if line.starts_with('"')
            && let (Some(entry), Some(more)) = (entry.as_mut(), unquote(line))
        {
            let target = match at {
                At::Id => Some(&mut entry.id),
                At::Plural => entry.plural.as_mut(),
                At::Form => entry.forms.last_mut(),
            };
            if let Some(text) = target {
                text.push_str(&more);
            }
        }
    }
    flush(&mut entry);
    entries
}

/// The translations of a PO file as (English text, translated text): a
/// counted text gives its English for one with its first form, and its
/// English for more with each other form (for the checks of a text's
/// width, every form is there)
pub fn parse_po(po: &str) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for Entry { id, plural, forms } in entries(po) {
        let mut forms = forms.into_iter();
        pairs.push((id, forms.next().unwrap_or_default()));
        if let Some(plural) = plural {
            pairs.extend(forms.map(|form| (plural.clone(), form)));
        }
    }
    pairs
}

/// The index in a catalog's languages of a locale name ("de_CH.UTF-8"): the
/// same language and region, else the same language
fn find_language(catalog: &Catalog, name: &str) -> Option<usize> {
    let name = name.split(['.', '@']).next().unwrap_or_default();
    let lang = name.split('_').next().unwrap_or_default();
    let languages = catalog.languages;
    languages
        .iter()
        .position(|(code, _)| *code == name)
        .or_else(|| languages.iter().position(|(code, _)| *code == lang))
        .or_else(|| {
            languages
                .iter()
                .position(|(code, _)| code.split('_').next() == Some(lang))
        })
}

/// The session language, when the program's catalog has a translation for
/// it: its index in the catalog's languages
fn language_index() -> Option<usize> {
    static LANGUAGE: OnceLock<Option<usize>> = OnceLock::new();
    // (nothing is kept before the program has said which catalog is its own)
    let catalog = CATALOG.get()?;
    *LANGUAGE.get_or_init(|| {
        // Same order as gettext: LANGUAGE (a list), LC_ALL, LC_MESSAGES, LANG
        let mut names = Vec::new();
        if let Ok(list) = std::env::var("LANGUAGE") {
            names.extend(list.split(':').map(str::to_owned));
        }
        for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(var) {
                names.push(value);
            }
        }
        for name in names.iter().filter(|name| !name.is_empty()) {
            if let Some(index) = find_language(catalog, name) {
                return Some(index);
            }
            let lang = name.split(['_', '.', '@']).next().unwrap_or_default();
            if matches!(lang, "en" | "C" | "POSIX") {
                return None;
            }
        }
        None
    })
}

/// The session language as the system names it ("fr_CH.UTF-8"), in the
/// same order as the texts: for the names of the apps in their launchers
pub fn locale() -> String {
    let first = std::env::var("LANGUAGE").ok().and_then(|list| {
        list.split(':')
            .find(|name| !name.is_empty())
            .map(str::to_owned)
    });
    first
        .or_else(|| {
            ["LC_ALL", "LC_MESSAGES", "LANG"]
                .iter()
                .find_map(|var| std::env::var(var).ok().filter(|value| !value.is_empty()))
        })
        .unwrap_or_default()
}

/// The session language code ("fr", "pt_BR"), when it has a translation
pub fn language() -> Option<&'static str> {
    let catalog = CATALOG.get()?;
    language_index().map(|index| catalog.languages[index].0)
}

/// The session language and its rules, when it has a translation
pub fn rules() -> Option<&'static Language> {
    rules_of(language()?)
}

fn rules_of(code: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|language| language.code == code)
}

/// The website's folder of the session language ("fr/"): "" for English,
/// and for a language the site does not have
pub fn site_folder() -> &'static str {
    site_folder_of(language())
}

fn site_folder_of(language: Option<&str>) -> &'static str {
    language
        .and_then(rules_of)
        .map_or("", |language| language.site)
}

/// The session language's translations
fn translations() -> Option<&'static [Entry]> {
    static TRANSLATIONS: OnceLock<Vec<Entry>> = OnceLock::new();
    let (catalog, index) = (CATALOG.get()?, language_index()?);
    Some(TRANSLATIONS.get_or_init(|| entries(catalog.languages[index].1)))
}

/// Translates an English text to the session language (English when the
/// text has no translation). A text may start with where it shows, for
/// words that read differently there, as glib's Q_() does: "App Library
/// folder|Web apps" is "Web apps" in English, "Applis web" in French.
pub fn tr(text: &'static str) -> &'static str {
    let english = without_context(text);
    translations()
        .and_then(|entries| entries.iter().find(|entry| entry.id == text))
        .and_then(|entry| entry.forms.first())
        .filter(|translated| !translated.is_empty())
        .map_or(english, String::as_str)
}

/// A counted text in the session language, in the form its count takes
/// (ngettext): its singular and plural English texts and the count, then
/// filled with the count like any other text. Each language has its own forms: Polish says
/// 1 aplikacja, 2 aplikacje, 5 aplikacji.
pub fn tr_n(one: &'static str, more: &'static str, count: u64) -> &'static str {
    let english = if count == 1 { one } else { more };
    let (Some(entries), Some(language)) = (translations(), rules()) else {
        return english;
    };
    entries
        .iter()
        .find(|entry| entry.id == one && entry.plural.as_deref() == Some(more))
        .and_then(|entry| entry.forms.get((language.plural)(count)))
        .filter(|translated| !translated.is_empty())
        .map_or(english, String::as_str)
}

/// A text without the place it shows ("App Library folder|Web apps": "Web
/// apps")
pub fn without_context(text: &str) -> &str {
    text.split_once('|').map_or(text, |(_, english)| english)
}

/// Image build test: every text of the program is in the template of its
/// catalog and translated in every language (a counted text in each of its
/// language's forms), and no file has texts that are no longer used. A
/// counted text is in `texts` twice: its English for one and for more.
pub fn check(catalog: &Catalog, texts: &[&str]) -> bool {
    let Catalog {
        languages,
        template,
        po_dir,
        template_name,
    } = catalog;
    let mut errors = 0;
    let template = entries(template);
    let ids: Vec<&str> = template
        .iter()
        .flat_map(|entry| std::iter::once(entry.id.as_str()).chain(entry.plural.as_deref()))
        .collect();
    for text in texts {
        if !ids.contains(text) {
            eprintln!("Not in {po_dir}/{template_name}: {text}");
            errors += 1;
        }
    }
    for id in &ids {
        if !texts.contains(id) {
            eprintln!("No longer used, remove it from {po_dir}/{template_name}: {id}");
            errors += 1;
        }
    }
    for (code, po) in *languages {
        let Some(language) = rules_of(code) else {
            eprintln!("{po_dir}/{code}.po: {code} is not in i18n::LANGUAGES");
            errors += 1;
            continue;
        };
        let header = format!("\"Plural-Forms: {}\\n\"", language.plural_forms);
        if !po.contains(&header) {
            eprintln!("{po_dir}/{code}.po: its header needs {header}");
            errors += 1;
        }
        let translated = entries(po);
        let same = |a: &Entry, b: &Entry| a.id == b.id && a.plural == b.plural;
        for entry in &template {
            let forms = if entry.plural.is_some() {
                language.forms
            } else {
                1
            };
            let complete = translated
                .iter()
                .find(|other| same(other, entry))
                .is_some_and(|other| {
                    other.forms.len() == forms && other.forms.iter().all(|form| !form.is_empty())
                });
            if !complete {
                eprintln!("No {code} translation ({forms} forms) for: {}", entry.id);
                errors += 1;
            }
        }
        for entry in &translated {
            if !template.iter().any(|other| same(other, entry)) {
                eprintln!(
                    "No longer used, remove it from {po_dir}/{code}.po: {}",
                    entry.id
                );
                errors += 1;
            }
        }
    }
    println!(
        "{} texts, {} languages, {errors} errors",
        texts.len(),
        languages.len()
    );
    errors == 0
}

/// A text without case or accents, to find and sort words as people type
/// them in the eight languages: "Łódź" is lodz, "Größe" grosse, "Œuvre"
/// oeuvre
pub fn fold(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ß' => folded.push_str("ss"),
            'æ' => folded.push_str("ae"),
            'œ' => folded.push_str("oe"),
            'ĳ' => folded.push_str("ij"),
            c => folded.push(match c {
                'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ą' => 'a',
                'ç' | 'ć' | 'č' => 'c',
                'ď' => 'd',
                'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' | 'ě' => 'e',
                'ğ' => 'g',
                'ì' | 'í' | 'î' | 'ï' | 'ī' | 'ı' => 'i',
                'ł' => 'l',
                'ñ' | 'ń' | 'ň' => 'n',
                'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => 'o',
                'ř' => 'r',
                'ś' | 'š' | 'ş' | 'ș' => 's',
                'ť' | 'ț' => 't',
                'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
                'ý' | 'ÿ' => 'y',
                'ź' | 'ż' | 'ž' => 'z',
                c => c,
            }),
        }
    }
    folded
}

/// A translated text with its {} replaced by a value
pub fn fill(text: &str, value: &str) -> String {
    let Some((before, after)) = text.split_once("{}") else {
        return text.to_owned();
    };
    let before = match language() {
        Some("it") => italian(before, value),
        Some("es") => spanish(before, value),
        _ => before.to_owned(),
    };
    format!("{before}{value}{after}")
}

/// Italian: the article before 8 and 11 drops its vowel, "dell’8 dicembre"
/// rather than "del 8 dicembre"
fn italian(before: &str, value: &str) -> String {
    if matches!(value.split(' ').next(), Some("8" | "11")) {
        for (article, short) in [
            ("del ", "dell’"),
            ("dal ", "dall’"),
            ("al ", "all’"),
            ("nel ", "nell’"),
            ("sul ", "sull’"),
            ("il ", "l’"),
            ("Il ", "L’"),
        ] {
            if let Some(rest) = before.strip_suffix(article)
                && (rest.is_empty() || rest.ends_with([' ', '(', '«']))
            {
                return format!("{rest}{short}");
            }
        }
    }
    before.to_owned()
}

/// Spanish: one o'clock is singular, "a la 01:30" rather than "a las 01:30"
/// (the apps write hours with two digits), at the start of a sentence too
fn spanish(before: &str, value: &str) -> String {
    if !(value.starts_with("1:") || value.starts_with("01:")) {
        return before.to_owned();
    }
    for (plural, singular) in [
        ("a las ", "a la "),
        ("A las ", "A la "),
        ("desde las ", "desde la "),
        ("hasta las ", "hasta la "),
    ] {
        if let Some(rest) = before.strip_suffix(plural) {
            return format!("{rest}{singular}");
        }
    }
    before.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letters_of_the_eight_languages_fold() {
        assert_eq!(
            fold("Œuvre d’Élodie à Noël, ça"),
            "oeuvre d’elodie a noel, ca"
        );
        assert_eq!(fold("Größe der Straße, ÄÖÜ"), "grosse der strasse, aou");
        assert_eq!(fold("Señor Pingüino"), "senor pinguino");
        assert_eq!(fold("Perché più così"), "perche piu cosi");
        assert_eq!(fold("Ĳsland, één"), "ijsland, een");
        assert_eq!(
            fold("Łódź Częstochowa Elbląg Gdańsk Źródło Żółw Ślęża"),
            "lodz czestochowa elblag gdansk zrodlo zolw sleza"
        );
        assert_eq!(fold("Ação em São Paulo"), "acao em sao paulo");
        // Sorted by it, a name with an accent takes its place
        let mut names = ["Zoé", "Łukasz", "Élodie", "anna"];
        names.sort_by_key(|name| fold(name));
        assert_eq!(names, ["anna", "Élodie", "Łukasz", "Zoé"]);
    }

    #[test]
    fn articles_before_a_value() {
        let it = |text: &str, value: &str| {
            let (before, after) = text.split_once("{}").unwrap();
            format!("{}{value}{after}", italian(before, value))
        };
        assert_eq!(
            it("Versione del {}", "8 dicembre"),
            "Versione dell’8 dicembre"
        );
        assert_eq!(it("Salvate il {}.", "11 marzo"), "Salvate l’11 marzo.");
        assert_eq!(
            it("Nessun controllo riuscito dal {}.", "8 maggio"),
            "Nessun controllo riuscito dall’8 maggio."
        );
        assert_eq!(it("Il {} è passato", "8 maggio"), "L’8 maggio è passato");
        assert_eq!(
            it("Versione del {}", "18 dicembre"),
            "Versione del 18 dicembre"
        );
        assert_eq!(
            it("Versione del {}", "1º dicembre"),
            "Versione del 1º dicembre"
        );
        assert_eq!(it("Fedel {}", "8 GB"), "Fedel 8 GB");
        assert_eq!(spanish("Se cierra a las ", "1:30"), "Se cierra a la ");
        assert_eq!(
            spanish("Comprobado hoy a las ", "01:30"),
            "Comprobado hoy a la "
        );
        assert_eq!(spanish("A las ", "01:05"), "A la ");
        assert_eq!(spanish("A las ", "10:05"), "A las ");
        assert_eq!(
            spanish("Al este, hasta las ", "01:00"),
            "Al este, hasta la "
        );
        assert_eq!(spanish("Se cierra a las ", "13:30"), "Se cierra a las ");
        assert_eq!(spanish("Se cierra a las ", "21:00"), "Se cierra a las ");
    }

    #[test]
    fn reads_a_po_file() {
        let po = r#"# A comment
msgid ""
msgstr ""
"Content-Type: text/plain; charset=UTF-8\n"

msgid "Close"
msgstr "Fermer"

#: where it is used
msgid "Say \"hi\"\nto {}"
msgstr ""
"Dites « bonjour »\n"
"à {}"

msgid ""
"A long "
"text"
msgstr "Un long texte"

  msgid "C:\\path"
  msgstr "C:\\chemin"

msgid "Not translated"
msgstr ""
"#;
        let entry = |id: &str, text: &str| (id.to_owned(), text.to_owned());
        assert_eq!(
            parse_po(po),
            [
                entry("Close", "Fermer"),
                entry("Say \"hi\"\nto {}", "Dites « bonjour »\nà {}"),
                entry("A long text", "Un long texte"),
                entry("C:\\path", "C:\\chemin"),
                entry("Not translated", ""),
            ]
        );
        assert!(parse_po("").is_empty());
        // A text without its translation line is left out
        assert!(parse_po("msgid \"Alone\"\n").is_empty());
    }

    const CATALOGS: [&Catalog; 5] = [&TOUR, &TOOLS, &PARENTAL, &SKY, &CAPSULE];

    #[test]
    fn reads_counted_texts() {
        let po = r#"msgid "{} app allowed"
msgid_plural "{} apps allowed"
msgstr[0] "{} aplikacja"
msgstr[1] "{} aplikacje"
msgstr[2] ""
"{} aplikacji"

msgid "Close"
msgstr "Zamknij"
"#;
        let forms = |forms: &[&str]| forms.iter().map(|form| (*form).to_owned()).collect();
        assert_eq!(
            entries(po),
            [
                Entry {
                    id: "{} app allowed".to_owned(),
                    plural: Some("{} apps allowed".to_owned()),
                    forms: forms(&["{} aplikacja", "{} aplikacje", "{} aplikacji"]),
                },
                Entry {
                    id: "Close".to_owned(),
                    plural: None,
                    forms: forms(&["Zamknij"]),
                },
            ]
        );
        // Every form, for the checks of a text's width
        let pairs: Vec<(String, String)> = parse_po(po);
        assert_eq!(pairs.len(), 4);
        assert_eq!(
            pairs[2],
            ("{} apps allowed".to_owned(), "{} aplikacji".to_owned())
        );
    }

    #[test]
    fn leaves_the_context_out() {
        assert_eq!(without_context("App Library folder|Web apps"), "Web apps");
        assert_eq!(without_context("Web apps"), "Web apps");
    }

    /// Every catalog of every program is read whole: as many texts as its
    /// template, so a line the reader does not understand shows here
    #[test]
    fn reads_every_catalog() {
        for catalog in CATALOGS {
            let texts = entries(catalog.template).len();
            assert!(texts > 10, "{}", catalog.template_name);
            for (code, po) in catalog.languages {
                assert_eq!(entries(po).len(), texts, "{}/{code}", catalog.po_dir);
            }
        }
    }

    /// The programs speak the languages of po/LINGUAS, in its order, each
    /// with its rules
    #[test]
    fn catalogs_have_the_languages_of_linguas() {
        let linguas: Vec<&str> = include_str!("../po/LINGUAS")
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect();
        let codes: Vec<&str> = LANGUAGES.iter().map(|language| language.code).collect();
        assert_eq!(codes, linguas);
        for catalog in CATALOGS {
            let codes: Vec<&str> = catalog.languages.iter().map(|(code, _)| *code).collect();
            assert_eq!(codes, linguas, "{}", catalog.po_dir);
        }
    }

    /// Each language's rule has as many forms as its header says
    #[test]
    fn plural_rules_match_their_headers() {
        for language in LANGUAGES {
            assert!(
                language
                    .plural_forms
                    .starts_with(&format!("nplurals={};", language.forms)),
                "{}",
                language.code
            );
        }
    }

    #[test]
    fn counts_take_their_form() {
        let forms = |code: &str| -> Vec<usize> {
            let rule = rules_of(code).unwrap().plural;
            [0, 1, 2, 5, 11, 21, 22, 112]
                .into_iter()
                .map(rule)
                .collect()
        };
        assert_eq!(forms("de"), [1, 0, 1, 1, 1, 1, 1, 1]);
        assert_eq!(forms("fr"), [0, 0, 1, 1, 1, 1, 1, 1]);
        assert_eq!(forms("nl"), [1, 0, 1, 1, 1, 1, 1, 1]);
        // 0 plików, 1 plik, 2 pliki, 5 plików, 11 plików, 21 plików, 22
        // pliki, 112 plików
        assert_eq!(forms("pl"), [2, 0, 1, 2, 2, 2, 1, 2]);
        assert_eq!(forms("pt_BR"), [1, 0, 1, 1, 1, 1, 1, 1]);
        for language in LANGUAGES {
            for n in 0..1000 {
                assert!(
                    (language.plural)(n) < language.forms,
                    "{} {n}",
                    language.code
                );
            }
        }
    }

    #[test]
    fn finds_the_language_of_a_locale() {
        let code = |name: &str| find_language(&TOUR, name).map(|index| TOUR.languages[index].0);
        assert_eq!(code("fr_FR.UTF-8"), Some("fr"));
        assert_eq!(code("fr"), Some("fr"));
        assert_eq!(code("de_CH.UTF-8@euro"), Some("de"));
        assert_eq!(code("it_IT"), Some("it"));
        assert_eq!(code("es_MX.UTF-8"), Some("es"));
        assert_eq!(code("nl_BE.UTF-8"), Some("nl"));
        assert_eq!(code("pl_PL.UTF-8"), Some("pl"));
        // The same language and region first, else another region of it
        assert_eq!(code("pt_BR.UTF-8"), Some("pt_BR"));
        assert_eq!(code("pt_PT.UTF-8"), Some("pt_BR"));
        assert_eq!(code("pt"), Some("pt_BR"));
        // English is the text itself; no translation for the others
        assert_eq!(code("en_US.UTF-8"), None);
        assert_eq!(code("C.UTF-8"), None);
        assert_eq!(code("ja_JP.UTF-8"), None);
        assert_eq!(code(""), None);
        // A language is not found by the first letters of another
        assert_eq!(code("fra"), None);
        assert_eq!(code("f"), None);
    }

    /// Every language of the apps opens the website in that language
    #[test]
    fn has_a_site_folder_for_every_language() {
        assert_eq!(site_folder_of(None), "");
        assert_eq!(site_folder_of(Some("ja")), "");
        for Language { code, .. } in LANGUAGES {
            assert_eq!(
                site_folder_of(Some(code)),
                format!("{}/", code.to_lowercase().replace('_', "-")),
                "{code}"
            );
        }
    }

    #[test]
    fn fills_the_first_place_only() {
        assert_eq!(fill("Version {} is ready", "45.1"), "Version 45.1 is ready");
        assert_eq!(fill("{} of {}", "1"), "1 of {}");
        assert_eq!(fill("No place", "x"), "No place");
        // A value that looks like a place is not filled again
        assert_eq!(fill("{} and {}", "{}"), "{} and {}");
    }
}
