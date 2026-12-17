// The catalogs: PO files, plural rules and folded letters, and the session's
// language, which each program reads once.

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

/// Runs in_a_session as a program of its own (this test binary again),
/// started with only these language variables: a program reads its
/// language once
fn session(case: &str, vars: &[(&str, &str)]) {
    let mut program = std::process::Command::new(std::env::current_exe().unwrap());
    program.args(["i18n::tests::in_a_session", "--exact", "--nocapture"]);
    for var in ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"] {
        program.env_remove(var);
    }
    let out = program
        .envs(vars.iter().copied())
        .env("STERENN_TEST_SESSION", case)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{case}: {said}");
    assert!(said.contains("1 passed"), "{case}: {said}");
}

const STAR: &str = "{done} star out of {total}";
const STARS: &str = "{done} stars out of {total}";

#[test]
fn each_program_speaks_its_session_s_language() {
    session("french", &[("LANGUAGE", "fr_CH.UTF-8:de")]);
    session("polish", &[("LANG", "pl_PL.UTF-8")]);
    session("italian", &[("LANG", "it_IT.UTF-8")]);
    session("spanish", &[("LANG", "es_ES.UTF-8")]);
    session(
        "english first",
        &[("LANGUAGE", "en_GB:fr"), ("LANG", "fr_FR.UTF-8")],
    );
    session(
        "first names set",
        &[("LANGUAGE", ":de_DE.UTF-8"), ("LANG", "fr_FR.UTF-8")],
    );
    session(
        "empty variables",
        &[
            ("LANGUAGE", ""),
            ("LC_ALL", ""),
            ("LC_MESSAGES", "nl_NL.UTF-8"),
        ],
    );
}

/// What a program sees, in the session each_program_speaks_its_session_s_language starts
#[test]
fn in_a_session() {
    let Ok(case) = std::env::var("STERENN_TEST_SESSION") else {
        return;
    };
    match case.as_str() {
        "french" => {
            // Nothing is kept before the program has said which catalog
            // is its own
            assert_eq!(language(), None);
            assert_eq!(tr("Close"), "Close");
            assert_eq!(tr_n(STAR, STARS, 1), STAR);
            assert_eq!(tr_n(STAR, STARS, 2), STARS);
            init(&TOUR);
            assert_eq!(language(), Some("fr"));
            assert_eq!(locale(), "fr_CH.UTF-8");
            assert_eq!(tr("Close"), "Fermer");
            assert_eq!(tr_n(STAR, STARS, 1), "{done} étoile sur {total}");
            assert_eq!(tr_n(STAR, STARS, 2), "{done} étoiles sur {total}");
            assert_eq!(site_folder(), "fr/");
            assert_eq!(fill("Jusqu’au {}", "8 décembre"), "Jusqu’au 8 décembre");
        }
        "italian" => {
            init(&TOUR);
            assert_eq!(fill("Fino al {}", "8 dicembre"), "Fino all’8 dicembre");
            assert_eq!(fill("Alle {}", "01:30"), "Alle 01:30");
        }
        "spanish" => {
            init(&TOUR);
            assert_eq!(fill("Se cierra a las {}", "01:30"), "Se cierra a la 01:30");
            assert_eq!(fill("Hasta el {}", "8"), "Hasta el 8");
        }
        "polish" => {
            init(&TOUR);
            assert_eq!(language(), Some("pl"));
            assert_eq!(rules().map(|rules| rules.code), Some("pl"));
            assert_eq!(locale(), "pl_PL.UTF-8");
            assert_eq!(site_folder(), "pl/");
            assert_eq!(tr("Close"), "Zamknij");
            assert_eq!(tr_n(STAR, STARS, 1), "{done} gwiazda z {total}");
            assert_eq!(tr_n(STAR, STARS, 3), "{done} gwiazdy z {total}");
            assert_eq!(tr_n(STAR, STARS, 5), "{done} gwiazd z {total}");
            // A counted text is its two English texts together
            assert_eq!(tr_n(STAR, "{done} other stars", 5), "{done} other stars");
        }
        "english first" => {
            init(&TOUR);
            assert_eq!(language(), None);
            assert_eq!(rules().map(|rules| rules.code), None);
            assert_eq!(locale(), "en_GB");
            assert_eq!(tr("Close"), "Close");
            assert_eq!(tr_n(STAR, STARS, 1), STAR);
            assert_eq!(site_folder(), "");
        }
        "first names set" => {
            init(&TOUR);
            assert_eq!(locale(), "de_DE.UTF-8");
            assert_eq!(language(), Some("de"));
            assert_eq!(tr("Close"), "Schließen");
        }
        "empty variables" => {
            init(&TOUR);
            assert_eq!(locale(), "nl_NL.UTF-8");
            assert_eq!(language(), Some("nl"));
            assert_eq!(tr("Close"), "Sluiten");
        }
        _ => panic!("no session {case}"),
    }
}

/// A catalog of the tests' own: its template, and French as its language
fn catalog(template: &str, languages: &[(&'static str, String)]) -> Catalog {
    let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    Catalog {
        languages: Box::leak(
            languages
                .iter()
                .map(|(code, po)| (*code, leak(po.clone())))
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        ),
        template: leak(template.to_owned()),
        po_dir: "po",
        template_name: "test.pot",
    }
}

#[test]
fn the_image_build_checks_each_catalog() {
    let entry = |id: &str, forms: &[&str]| match forms {
        [one] => format!("msgid \"{id}\"\nmsgstr \"{one}\"\n\n"),
        _ => {
            let mut text = format!("msgid \"{id}\"\nmsgid_plural \"{id}s\"\n");
            for (i, form) in forms.iter().enumerate() {
                text += &format!("msgstr[{i}] \"{form}\"\n");
            }
            text + "\n"
        }
    };
    let template = entry("Close", &[""]) + &entry("{done} star", &["", ""]);
    let header = "msgid \"\"\nmsgstr \"\"\n\"Plural-Forms: nplurals=2; plural=(n > 1);\\n\"\n\n";
    let fermer = entry("Close", &["Fermer"]);
    let star = entry("{done} star", &["{done} étoile", "{done} étoiles"]);
    let texts = ["Close", "{done} star", "{done} stars"];
    let french = |po: String| catalog(&template, &[("fr", po)]);
    let good = format!("{header}{fermer}{star}");
    assert!(check(&french(good.clone()), &texts));
    // Each fault alone, then with another (each one counts)
    let faults: Vec<(Catalog, Vec<&str>)> = vec![
        // A text not in the template, one no longer used
        (
            french(good.clone()),
            vec!["Close", "Open", "{done} star", "{done} stars"],
        ),
        (french(good.clone()), vec!["{done} star", "{done} stars"]),
        // A language the programs do not know, a header without the plural
        (catalog(&template, &[("xx", good.clone())]), texts.to_vec()),
        (french(format!("{fermer}{star}")), texts.to_vec()),
        // No translation, an empty one, a form missing, one no longer used
        (french(format!("{header}{star}")), texts.to_vec()),
        (
            french(format!("{header}{}{star}", entry("Close", &[""]))),
            texts.to_vec(),
        ),
        (
            french(format!(
                "{header}{fermer}{}",
                entry("{done} star", &["{done} étoile"])
            )),
            texts.to_vec(),
        ),
        (
            french(format!("{good}{}", entry("Gone", &["Parti"]))),
            texts.to_vec(),
        ),
    ];
    for (catalog, texts) in &faults {
        assert!(!check(catalog, texts), "{:?} {texts:?}", catalog.languages);
    }
    let pairs: Vec<(Catalog, Vec<&str>)> = vec![
        (
            french(good.clone()),
            vec!["Open", "{done} star", "{done} stars"],
        ),
        (
            catalog(
                &template,
                &[("xx", good.clone()), ("fr", format!("{fermer}{star}"))],
            ),
            texts.to_vec(),
        ),
        (
            french(format!("{header}{star}{}", entry("Gone", &["Parti"]))),
            texts.to_vec(),
        ),
    ];
    for (catalog, texts) in &pairs {
        assert!(!check(catalog, texts), "{:?} {texts:?}", catalog.languages);
    }
}
