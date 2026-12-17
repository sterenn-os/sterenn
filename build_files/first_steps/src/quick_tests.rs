// quick.rs' tests: the keyboard shortcuts it shows are those of the
// shortcuts sheet, its first rows fit, its actions are found by their words
// in every language, and the guide's examples of what to type find something.

use super::*;
use std::collections::HashMap;

/// What a language's catalog says (English: as it is)
fn translator(code: &str) -> &'static dyn Fn(&'static str) -> &'static str {
    let Some(po) = crate::i18n::TOOLS
        .languages
        .iter()
        .find(|(language, _)| *language == code)
        .map(|(_, po)| *po)
    else {
        return &|text| text;
    };
    let texts: &'static HashMap<String, String> =
        Box::leak(Box::new(crate::i18n::parse_po(po).into_iter().collect()));
    Box::leak(Box::new(move |text| {
        texts.get(text).map_or(text, String::as_str)
    }))
}

/// The actions a search finds, in a language
fn actions(query: &str, code: &str) -> Vec<Entry> {
    let translate = translator(code);
    ACTIONS
        .iter()
        .filter(|(entry, own)| {
            entry
                .own()
                .is_some_and(|(title, ..)| finds(&typed(query), title, own, translate))
        })
        .map(|(entry, _)| *entry)
        .collect()
}

/// The shortcuts the menu shows are on the shortcuts sheet, which the
/// image build checks against the shortcuts COSMIC really has
/// (shortcuts.rs, `sterenn-tour --check-shortcuts`)
#[test]
fn shortcuts_are_on_the_sheet() {
    let sheet = include_str!("shortcuts.rs");
    let mut shown = 0;
    for (entry, _) in ACTIONS {
        if let Some((_, _, _, Some(keys))) = entry.own() {
            assert!(
                sheet.contains(&format!("(\"{keys}\", ")),
                "{keys} is not on the shortcuts sheet"
            );
            shown += 1;
        }
    }
    assert_eq!(shown, 4);
}

/// Eight rows at most fit the window without scrolling; a child's are
/// their own
#[test]
fn first_rows_fit() {
    let adult = first_rows(false, false);
    assert_eq!(adult.len(), 8);
    assert!(adult.contains(&Entry::Found(Found::Tool(Tool::Parental))));
    for more_time in [false, true] {
        let child = first_rows(true, more_time);
        assert!(child.len() <= 8);
        assert_eq!(child.contains(&Entry::MoreTime), more_time);
        assert!(!child.contains(&Entry::Found(Found::Tool(Tool::Parental))));
        assert!(child.contains(&Entry::Found(Found::Tool(Tool::Look))));
    }
    for child in [false, true] {
        assert!(first_rows(child, false).contains(&Entry::SwitchUser));
        assert!(first_rows(child, false).contains(&Entry::Power));
    }
}

/// Each action is found by its people's words, in every language
#[test]
fn actions_are_found_in_every_language() {
    let cases: &[(&str, &[(&str, Entry)])] = &[
        (
            "en",
            &[
                ("shut down", Entry::Power),
                ("restart", Entry::Power),
                ("other account", Entry::SwitchUser),
                ("log out", Entry::LogOut),
                ("suspend", Entry::Sleep),
                ("screenshot", Entry::Screenshot),
            ],
        ),
        (
            "fr",
            &[
                ("eteindre", Entry::Power),
                ("redémarrer", Entry::Power),
                ("changer d'utilisateur", Entry::SwitchUser),
                ("deconnexion", Entry::LogOut),
                ("veille", Entry::Sleep),
                ("capture", Entry::Screenshot),
                ("verrouiller", Entry::Lock),
                ("plus de temps", Entry::MoreTime),
            ],
        ),
        (
            "de",
            &[
                ("herunterfahren", Entry::Power),
                ("benutzer wechseln", Entry::SwitchUser),
                ("abmelden", Entry::LogOut),
                ("bildschirmfoto", Entry::Screenshot),
            ],
        ),
        (
            "es",
            &[
                ("apagar", Entry::Power),
                ("cerrar sesion", Entry::LogOut),
                ("suspender", Entry::Sleep),
            ],
        ),
        (
            "it",
            &[
                ("spegnere", Entry::Power),
                ("cambiare utente", Entry::SwitchUser),
                ("sospendere", Entry::Sleep),
            ],
        ),
        (
            "pt_BR",
            &[
                ("desligar", Entry::Power),
                ("trocar de usuario", Entry::SwitchUser),
                ("captura de tela", Entry::Screenshot),
            ],
        ),
        (
            "nl",
            &[
                ("uitschakelen", Entry::Power),
                ("gebruiker wisselen", Entry::SwitchUser),
                ("afmelden", Entry::LogOut),
                ("slaapstand", Entry::Sleep),
                ("schermafbeelding", Entry::Screenshot),
                ("vergrendelen", Entry::Lock),
            ],
        ),
        (
            "pl",
            &[
                ("wyłącz", Entry::Power),
                ("wylacz", Entry::Power),
                ("przełącz użytkownika", Entry::SwitchUser),
                ("wyloguj", Entry::LogOut),
                ("uśpij", Entry::Sleep),
                ("zrzut ekranu", Entry::Screenshot),
                ("zablokuj", Entry::Lock),
            ],
        ),
    ];
    // Every language of po/LINGUAS has its words here
    for language in crate::i18n::LANGUAGES {
        assert!(
            cases.iter().any(|(code, _)| *code == language.code),
            "no words for {}",
            language.code
        );
    }
    for (code, queries) in cases {
        for (query, entry) in *queries {
            let found = actions(query, code);
            assert!(found.contains(entry), "{code} {query}: {found:?}");
        }
    }
    // Words that are not an action find none of them
    assert!(actions("imprimante", "fr").is_empty());
    assert!(actions("mise a jour", "fr").is_empty());
}

/// The guide promises that the words it gives as examples find something
/// (website/guide/*/start.txt, the quick menu's part): an action, or
/// Control Center's search
#[test]
fn the_guides_examples_find_something() {
    let guide = concat!(env!("CARGO_MANIFEST_DIR"), "/../../website/guide");
    // Each language's quotes around an example (a Dutch ’ is also an
    // apostrophe: only what an opening quote starts is an example)
    let guides = [
        ("en", "en", '"', '"'),
        ("fr", "fr", '«', '»'),
        ("de", "de", '„', '“'),
        ("es", "es", '«', '»'),
        ("it", "it", '«', '»'),
        ("pt-br", "pt_BR", '“', '”'),
        ("nl", "nl", '‘', '’'),
        ("pl", "pl", '„', '”'),
    ];
    for language in crate::i18n::LANGUAGES {
        assert!(
            guides.iter().any(|(_, code, ..)| *code == language.code),
            "no guide for {}",
            language.code
        );
    }
    for (dir, code, open, close) in guides {
        let page = std::fs::read_to_string(format!("{guide}/{dir}/start.txt")).unwrap();
        let part = page
            .split("{#quick-menu}")
            .nth(1)
            .and_then(|after| after.lines().find(|line| !line.trim().is_empty()))
            .unwrap();
        let mut examples = Vec::new();
        let mut rest = part;
        while let Some((_, after)) = rest.split_once(open)
            && let Some((example, after)) = after.split_once(close)
        {
            if !example.trim().is_empty() {
                examples.push(example.trim());
            }
            rest = after;
        }
        assert!(examples.len() >= 3, "{dir}: {examples:?}");
        let translate = translator(code);
        for example in examples {
            let found = crate::overview::search_in(example, &|_| true, translate);
            assert!(
                !found.is_empty() || !actions(example, code).is_empty(),
                "{dir}: “{example}” finds nothing"
            );
        }
    }
}
