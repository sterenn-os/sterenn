// overview_search.rs' tests: accents folded, settings, kinds of apps and
// everyday words found in every language, the guide opened on the words.

use super::*;
use std::collections::HashMap;

#[test]
fn folds_accents() {
    assert_eq!(words("Thème Sombre"), ["theme", "sombre"]);
    assert_eq!(words("Fond d’écran"), ["fond", "d", "ecran"]);
    assert_eq!(words("Größe"), ["grosse"]);
}

/// The tool a result opens, or the page of COSMIC Settings
fn place(found: Found) -> String {
    match found {
        Found::Tool(tool) | Found::Setting(_, tool) => tool.name().to_owned(),
        Found::Name => "name".to_owned(),
        Found::Apps(_) => Tool::Apps.name().to_owned(),
        Found::Cosmic(_, page) => format!("settings:{page}"),
    }
}

/// What a language's catalog says
fn translator(code: &str) -> impl Fn(&'static str) -> &'static str {
    let po = crate::i18n::TOOLS
        .languages
        .iter()
        .find(|(language, _)| *language == code)
        .map(|(_, po)| *po)
        .unwrap();
    let texts: &'static HashMap<String, String> =
        Box::leak(Box::new(crate::i18n::parse_po(po).into_iter().collect()));
    move |text| texts.get(text).map_or(text, String::as_str)
}

#[test]
fn finds_settings() {
    let english = |text| text;
    let pages = |query| {
        search_in(query, &|_| true, &english)
            .into_iter()
            .map(place)
            .collect::<Vec<_>>()
    };
    assert_eq!(pages("steam"), ["apps"]);
    assert!(pages("dark").contains(&"look".to_owned()));
    assert!(pages("BIOS").contains(&"advanced".to_owned()));
    assert!(pages("backup").contains(&"backup".to_owned()));
    assert_eq!(pages("rename")[0], "name");
    assert_eq!(pages("hostname"), ["name"]);
    assert_eq!(pages("wifi")[0], "settings:wireless");
    assert!(pages("nothing like this").is_empty());
    // The tour of the first start, on Get help
    assert_eq!(pages("first steps")[0], "help");
    assert!(pages("tour").contains(&"help".to_owned()));
    // Every word counts
    let battery = pages("battery limit");
    assert!(!battery.is_empty() && battery.iter().all(|page| page == "battery"));
    // Only what the account gets: neither Parental controls nor
    // Advanced and its settings for a child
    let child = |tool| tool != Tool::Parental && tool != Tool::Advanced;
    assert!(
        !search_in("parental", &child, &english)
            .into_iter()
            .any(|found| found == Found::Tool(Tool::Parental))
    );
    for query in ["terminal", "BIOS", "FlatPark", "virtual machines"] {
        let found = search_in(query, &child, &english);
        assert!(
            !found.iter().any(|found| matches!(
                found,
                Found::Tool(Tool::Advanced) | Found::Setting(_, Tool::Advanced)
            )),
            "{query}: {found:?}"
        );
    }
}

/// A word of three letters is not looked for in what a tool does: "son"
/// is the sound, not What's inside ("son nom")
#[test]
fn short_words_stay_out_of_the_leads() {
    let french = translator("fr");
    let found = search_in("son", &|_| true, &french);
    assert!(!found.contains(&Found::Tool(Tool::Inside)), "{found:?}");
    assert_eq!(found.first(), Some(&Found::Cosmic("Sound", "sound")));
}

/// A kind of apps opens its own list, not the tiles of Install apps
#[test]
fn a_kind_of_apps_opens_its_list() {
    let english = |text| text;
    let found = search_in("games", &|_| true, &english);
    let games = Found::Apps(crate::apps::GAMES);
    assert_eq!(found.first(), Some(&games));
    assert!(matches!(games.message(), Message::Apps(crate::apps::GAMES)));
}

/// What people type in French (the review of the toolbox, 30 Nov 2026)
/// leads first where they want to go: a tool, or a page of COSMIC
/// Settings. Where two places fit, the first one of them.
#[test]
fn everyday_words_lead_to_the_right_place() {
    let french = translator("fr");
    let first = |query: &str| {
        search_in(query, &|_| true, &french)
            .first()
            .copied()
            .map_or_else(|| "nothing".to_owned(), place)
    };
    let cases: &[(&str, &[&str])] = &[
        ("wifi", &["settings:wireless"]),
        ("wi-fi", &["settings:wireless"]),
        ("internet", &["settings:wireless", "settings:network"]),
        ("imprimante", &["print"]),
        ("imprimer", &["print"]),
        ("écran", &["settings:displays"]),
        ("son", &["settings:sound"]),
        ("bluetooth", &["settings:bluetooth"]),
        ("mot de passe", &["settings:users", "apps"]),
        ("virus", &["update"]),
        ("antivirus", &["update"]),
        ("lent", &["space", "help"]),
        ("langue", &["settings:region-language"]),
        ("clavier", &["settings:keyboard"]),
        ("fond d'écran", &["settings:wallpaper", "look"]),
        ("souris", &["settings:mouse"]),
        ("sauvegarde", &["backup"]),
        ("sauvegarder", &["backup"]),
        ("photos", &["apps", "backup"]),
        ("désinstaller", &["apps"]),
        ("supprimer", &["space"]),
        ("windows", &["fonts", "advanced"]),
        ("jeux", &["apps"]),
        ("word", &["apps"]),
        ("excel", &["apps"]),
        ("whatsapp", &["web-apps"]),
        ("netflix", &["web-apps"]),
        ("prime video", &["web-apps"]),
        ("enfant", &["parental-controls"]),
        ("parental", &["parental-controls"]),
        ("batterie", &["battery"]),
        ("disque", &["disks", "space"]),
        ("usb", &["backup", "disks"]),
        ("mise à jour", &["update"]),
        ("mettre à jour", &["update"]),
        ("nom", &["name"]),
        ("renommer", &["name"]),
        ("thème", &["look"]),
        ("sombre", &["look"]),
        ("trop petit", &["look"]),
        ("plus grand", &["look"]),
        ("bug", &["help"]),
        ("problème", &["help", "repair", "rollback"]),
        ("aide", &["help"]),
        ("terminal", &["advanced"]),
        ("steam", &["apps"]),
        ("zoom", &["apps", "settings:accessibility"]),
        ("skype", &["apps"]),
        ("pdf", &["apps", "settings:default-apps"]),
        ("scanner", &["print"]),
        ("compte", &["settings:users"]),
        ("utilisateur", &["settings:users"]),
        ("heure", &["settings:date-time"]),
        ("nvidia", &["nvidia"]),
        ("pilote", &["nvidia"]),
        ("corbeille", &["space"]),
        ("nettoyer", &["space"]),
        ("espace", &["space"]),
        ("police", &["fonts"]),
        ("navigateur", &["apps", "settings:default-apps"]),
        ("chrome", &["apps"]),
        ("mail", &["apps", "settings:default-apps"]),
        ("email", &["apps", "settings:default-apps"]),
        ("avatar", &["picture"]),
        ("image", &["picture"]),
        ("minecraft", &["apps"]),
        ("mode dev", &["apps"]),
        ("mode développeur", &["apps"]),
        ("arduino", &["apps"]),
        ("fortnite", &["apps"]),
        ("rollback", &["rollback"]),
    ];
    assert_eq!(cases.len(), 71);
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(query, places)| {
            let found = first(query);
            (!places.contains(&found.as_str())).then(|| format!("{query} → {found}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same words find the same places in every language
#[test]
fn every_language_has_its_words() {
    let cases = [
        ("fr", "imprimante", "print"),
        ("fr", "controle parental", "parental-controls"),
        ("de", "drucker", "print"),
        ("de", "wlan", "settings:wireless"),
        ("de", "kindersicherung", "parental-controls"),
        ("es", "impresora", "print"),
        ("es", "pantalla", "settings:displays"),
        ("it", "stampante", "print"),
        ("it", "sfondo", "settings:wallpaper"),
        ("pt_BR", "impressora", "print"),
        ("pt_BR", "tela", "settings:displays"),
        ("nl", "printer", "print"),
        ("nl", "ouderlijk toezicht", "parental-controls"),
        ("nl", "schermachtergrond", "settings:wallpaper"),
        ("pl", "drukarka", "print"),
        ("pl", "kontrola rodzicielska", "parental-controls"),
        ("pl", "tapeta", "settings:wallpaper"),
    ];
    for language in crate::i18n::LANGUAGES {
        assert!(
            cases.iter().any(|(code, ..)| *code == language.code),
            "no words for {}",
            language.code
        );
    }
    for (code, query, expected) in cases {
        let translate = translator(code);
        let found = search_in(query, &|_| true, &translate)
            .first()
            .copied()
            .map_or_else(|| "nothing".to_owned(), place);
        assert_eq!(found, expected, "{code}: {query}");
    }
}

#[test]
fn opens_the_guide_on_the_words() {
    assert_eq!(encoded("mot de passe"), "mot%20de%20passe");
    assert_eq!(encoded("écran"), "%C3%A9cran");
}
