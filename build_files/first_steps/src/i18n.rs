// Translations shared by Sterenn OS's apps (the tours, Tools with its
// Updates page, Parental controls and its service): gettext PO files read at
// build time, one catalog per program (TOUR, TOOLS, PARENTAL). A program
// says which one is its own first thing (`init`); until then, and for a
// language without a translation, a text stays in English.

use std::sync::OnceLock;

/// The translations of a program
pub struct Catalog {
    /// (code, PO file contents), one per language. To add a language, add
    /// its file to each catalog: pt_BR is a regional variant, also used
    /// for the other variants of its language when they have no file of
    /// their own.
    pub languages: &'static [(&'static str, &'static str)],
    /// Contents of its .pot file, the list of English texts
    pub template: &'static str,
    /// Where they are, for the messages of `check`
    pub po_dir: &'static str,
    pub template_name: &'static str,
}

/// The tours (sterenn-tour): copies of po/sterenn-tour.pot
pub static TOUR: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/de.po")),
        ("es", include_str!("../po/es.po")),
        ("fr", include_str!("../po/fr.po")),
        ("it", include_str!("../po/it.po")),
        ("pt_BR", include_str!("../po/pt_BR.po")),
    ],
    template: include_str!("../po/sterenn-tour.pot"),
    po_dir: "po",
    template_name: "sterenn-tour.pot",
};

/// Control Center (sterenn-tools)
pub static TOOLS: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/tools/de.po")),
        ("es", include_str!("../po/tools/es.po")),
        ("fr", include_str!("../po/tools/fr.po")),
        ("it", include_str!("../po/tools/it.po")),
        ("pt_BR", include_str!("../po/tools/pt_BR.po")),
    ],
    template: include_str!("../po/tools/sterenn-tools.pot"),
    po_dir: "po/tools",
    template_name: "sterenn-tools.pot",
};

/// Parental controls: the app, and its service for the texts of the login
/// check
pub static PARENTAL: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/parental/de.po")),
        ("es", include_str!("../po/parental/es.po")),
        ("fr", include_str!("../po/parental/fr.po")),
        ("it", include_str!("../po/parental/it.po")),
        ("pt_BR", include_str!("../po/parental/pt_BR.po")),
    ],
    template: include_str!("../po/parental/sterenn-parental-controls.pot"),
    po_dir: "po/parental",
    template_name: "sterenn-parental-controls.pot",
};

/// Tonight's sky (sterenn-sky): a catalog of its own, so that the app can
/// leave the image one day
pub static SKY: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/sky/de.po")),
        ("es", include_str!("../po/sky/es.po")),
        ("fr", include_str!("../po/sky/fr.po")),
        ("it", include_str!("../po/sky/it.po")),
        ("pt_BR", include_str!("../po/sky/pt_BR.po")),
    ],
    template: include_str!("../po/sky/sterenn-sky.pot"),
    po_dir: "po/sky",
    template_name: "sterenn-sky.pot",
};

/// Capsule of the day (sterenn-capsule), with the titles and texts of its
/// capsules: a catalog of its own too
pub static CAPSULE: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/capsule/de.po")),
        ("es", include_str!("../po/capsule/es.po")),
        ("fr", include_str!("../po/capsule/fr.po")),
        ("it", include_str!("../po/capsule/it.po")),
        ("pt_BR", include_str!("../po/capsule/pt_BR.po")),
    ],
    template: include_str!("../po/capsule/sterenn-capsule.pot"),
    po_dir: "po/capsule",
    template_name: "sterenn-capsule.pot",
};

/// Downloads: the window (sterenn-downloads) and its engine's
/// notifications (sterenn-downloads-engine)
pub static DOWNLOADS: Catalog = Catalog {
    languages: &[
        ("de", include_str!("../po/downloads/de.po")),
        ("es", include_str!("../po/downloads/es.po")),
        ("fr", include_str!("../po/downloads/fr.po")),
        ("it", include_str!("../po/downloads/it.po")),
        ("pt_BR", include_str!("../po/downloads/pt_BR.po")),
    ],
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

/// The translations of a PO file: (English text, translated text), without
/// the header. Only what our files use: msgid and msgstr strings, on one or
/// more lines, with \" \\ and \n escapes.
pub fn parse_po(po: &str) -> Vec<(String, String)> {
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
    let mut entries = Vec::new();
    let (mut msgid, mut msgstr) = (None::<String>, None::<String>);
    let mut flush = |msgid: &mut Option<String>, msgstr: &mut Option<String>| {
        if let (Some(id), Some(text)) = (msgid.take(), msgstr.take())
            && !id.is_empty()
        {
            entries.push((id, text));
        }
    };
    for line in po.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("msgid ") {
            flush(&mut msgid, &mut msgstr);
            msgid = unquote(rest);
        } else if let Some(rest) = line.strip_prefix("msgstr ") {
            msgstr = unquote(rest);
        } else if line.starts_with('"') {
            let target = if msgstr.is_some() {
                &mut msgstr
            } else {
                &mut msgid
            };
            if let (Some(text), Some(more)) = (target.as_mut(), unquote(line)) {
                text.push_str(&more);
            }
        }
    }
    flush(&mut msgid, &mut msgstr);
    entries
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

/// The website's folder of the session language ("fr/"): "" for English,
/// and for a language the site does not have
pub fn site_folder() -> &'static str {
    site_folder_of(language())
}

fn site_folder_of(language: Option<&str>) -> &'static str {
    match language {
        Some("pt_BR") => "pt-br/",
        Some("fr") => "fr/",
        Some("de") => "de/",
        Some("es") => "es/",
        Some("it") => "it/",
        _ => "",
    }
}

/// Translates an English text to the session language (English when the
/// text has no translation). A text may start with where it shows, for
/// words that read differently there, as glib's Q_() does: "App Library
/// folder|Web apps" is "Web apps" in English, "Applis web" in French.
pub fn tr(text: &'static str) -> &'static str {
    static TRANSLATIONS: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let english = without_context(text);
    let (Some(catalog), Some(index)) = (CATALOG.get(), language_index()) else {
        return english;
    };
    TRANSLATIONS
        .get_or_init(|| parse_po(catalog.languages[index].1))
        .iter()
        .find(|(id, translated)| id == text && !translated.is_empty())
        .map_or(english, |(_, translated)| translated.as_str())
}

/// A text without the place it shows ("App Library folder|Web apps": "Web
/// apps")
pub fn without_context(text: &str) -> &str {
    text.split_once('|').map_or(text, |(_, english)| english)
}

/// Image build test: every text of the program is in the template of its
/// catalog and translated in every language, and no file has texts that are
/// no longer used
pub fn check(catalog: &Catalog, texts: &[&str]) -> bool {
    let Catalog {
        languages,
        template,
        po_dir,
        template_name,
    } = catalog;
    let mut errors = 0;
    let template: Vec<String> = parse_po(template).into_iter().map(|(id, _)| id).collect();
    for text in texts {
        if !template.iter().any(|id| id == text) {
            eprintln!("Not in {po_dir}/{template_name}: {text}");
            errors += 1;
        }
    }
    for id in &template {
        if !texts.contains(&id.as_str()) {
            eprintln!("No longer used, remove it from {po_dir}/{template_name}: {id}");
            errors += 1;
        }
    }
    for (code, po) in *languages {
        let entries = parse_po(po);
        for text in texts {
            if !entries.iter().any(|(id, tr)| id == text && !tr.is_empty()) {
                eprintln!("No {code} translation for: {text}");
                errors += 1;
            }
        }
        for (id, _) in &entries {
            if !texts.contains(&id.as_str()) {
                eprintln!("No longer used, remove it from {po_dir}/{code}.po: {id}");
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

    const CATALOGS: [&Catalog; 3] = [&TOUR, &TOOLS, &PARENTAL];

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
            let texts = parse_po(catalog.template).len();
            assert!(texts > 10, "{}", catalog.template_name);
            for (code, po) in catalog.languages {
                assert_eq!(parse_po(po).len(), texts, "{}/{code}", catalog.po_dir);
            }
        }
    }

    /// The programs speak the same languages, in the same order
    #[test]
    fn catalogs_have_the_same_languages() {
        let codes = |catalog: &Catalog| -> Vec<&str> {
            catalog.languages.iter().map(|(code, _)| *code).collect()
        };
        for catalog in CATALOGS {
            assert_eq!(codes(catalog), codes(&TOUR), "{}", catalog.po_dir);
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
        for (code, _) in TOUR.languages {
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
