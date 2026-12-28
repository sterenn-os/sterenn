// The live session's languages and keyboards, for the language screen
// (live_start.rs) and the welcome tour's first page (tour_live.rs). What is
// chosen goes to systemd-localed, whose language and keyboard the
// installer starts with, and to COSMIC's keyboard setting, which applies
// at once.

use super::*;
use crate::i18n::{self, LANGUAGES};

/// English: the language of the texts themselves, not in i18n::LANGUAGES
const ENGLISH: (&str, &str) = ("en", "English");

/// Where the live session keeps what was chosen: the LANG value
/// (sterenn-live-start reads it before the desktop starts)
pub(super) const CHOSEN: &str = "live-language";

/// The country sterenn-live-timezone found ("LU"), when the network
/// answered
pub(super) const COUNTRY: &str = "/run/sterenn/live-country";

/// The live-only helper that restarts the trial session (greetd runs its
/// first session again, in the language chosen)
const RESTART: &str = "/usr/libexec/sterenn-live-restart";

/// A keyboard layout as XKB names it, and its name in the catalog
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Layout {
    pub(super) layout: &'static str,
    pub(super) variant: &'static str,
    pub(super) name: &'static str,
}

impl Layout {
    /// The same keys, whatever its name (Belgian, French (Belgium))
    pub(super) fn same(self, other: Layout) -> bool {
        self.layout == other.layout && self.variant == other.variant
    }
}

const fn layout(layout: &'static str, variant: &'static str, name: &'static str) -> Layout {
    Layout {
        layout,
        variant,
        name,
    }
}

pub(super) const US: Layout = layout("us", "", "English (US)");
const UK: Layout = layout("gb", "", "English (UK)");
const US_INTL: Layout = layout("us", "altgr-intl", "English (US, international)");
const FR: Layout = layout("fr", "", "French (AZERTY)");
const FR_BE: Layout = layout("be", "", "French (Belgium)");
const FR_CH: Layout = layout("ch", "fr", "French (Switzerland)");
const FR_CA: Layout = layout("ca", "", "French (Canada)");
const BEPO: Layout = layout("fr", "bepo", "French (BÉPO)");
const DE: Layout = layout("de", "", "German");
const DE_CH: Layout = layout("ch", "", "German (Switzerland)");
const DE_AT: Layout = layout("at", "", "German (Austria)");
const ES: Layout = layout("es", "", "Spanish");
const LATAM: Layout = layout("latam", "", "Spanish (Latin America)");
const IT: Layout = layout("it", "", "Italian");
const NL_BE: Layout = layout("be", "", "Belgian");
const PL: Layout = layout("pl", "", "Polish");
const BR: Layout = layout("br", "", "Portuguese (Brazil)");
const PT: Layout = layout("pt", "", "Portuguese (Portugal)");

/// The usual layouts of a language's countries, the most common first,
/// then English (US)
pub(super) fn layouts(code: &str) -> &'static [Layout] {
    match code {
        "fr" => &[FR, FR_BE, FR_CH, FR_CA, BEPO, US],
        "de" => &[DE, DE_CH, DE_AT, US],
        "es" => &[ES, LATAM, US],
        "it" => &[IT, US],
        "nl" => &[US_INTL, NL_BE, US],
        "pl" => &[PL, US],
        "pt_BR" => &[BR, PT, US],
        _ => &[US, UK, US_INTL],
    }
}

/// Spanish-speaking countries of Latin America
const LATIN_AMERICA: &[&str] = &[
    "AR", "BO", "CL", "CO", "CR", "CU", "DO", "EC", "GT", "HN", "MX", "NI", "PA", "PE", "PR", "PY",
    "SV", "UY", "VE",
];

/// The language most people speak in a country (ISO 3166 code), among
/// those the apps have
pub(super) fn language_of(country: &str) -> &'static str {
    match country {
        "FR" | "MC" | "BE" | "LU" => "fr",
        "DE" | "AT" | "CH" | "LI" => "de",
        "ES" => "es",
        "IT" | "SM" | "VA" => "it",
        "NL" => "nl",
        "PL" => "pl",
        "BR" | "PT" | "AO" | "MZ" => "pt_BR",
        _ if LATIN_AMERICA.contains(&country) => "es",
        _ => "en",
    }
}

/// The layout a language is typed with in a country (None: unknown), else
/// the language's first
pub(super) fn layout_for(code: &str, country: Option<&str>) -> Layout {
    let local = match (code, country.unwrap_or_default()) {
        ("fr", "BE") => Some(FR_BE),
        // (Luxembourg types French on the Swiss layout)
        ("fr", "CH" | "LU") => Some(FR_CH),
        ("fr", "CA") => Some(FR_CA),
        ("de", "CH" | "LI" | "LU") => Some(DE_CH),
        ("de", "AT") => Some(DE_AT),
        ("nl", "BE") => Some(NL_BE),
        ("pt_BR", "PT" | "AO" | "MZ") => Some(PT),
        ("en", "GB" | "IE") => Some(UK),
        ("es", country) if LATIN_AMERICA.contains(&country) => Some(LATAM),
        _ => None,
    };
    local.unwrap_or(layouts(code)[0])
}

/// The country a layout is made for, for the locale's region
fn region_of(layout: Layout) -> Option<&'static str> {
    Some(match layout.layout {
        "us" => "US",
        "gb" => "GB",
        "fr" => "FR",
        "be" => "BE",
        "ch" => "CH",
        "ca" => "CA",
        "de" => "DE",
        "at" => "AT",
        "es" => "ES",
        "it" => "IT",
        "nl" => "NL",
        "pl" => "PL",
        "br" => "BR",
        "pt" => "PT",
        _ => return None,
    })
}

/// The locale for a language: in the country the person is in when the
/// system has it (fr_LU), else in the keyboard's country (fr_CH), else the
/// language's own (fr_FR). `available`: the system's locales as `locale -a`
/// names them ("fr_CH.utf8"). Empty when unknown.
pub(super) fn locale(
    code: &str,
    country: Option<&str>,
    layout: Layout,
    available: &[String],
) -> String {
    let language = code.split('_').next().unwrap_or(code);
    let own = match code {
        "en" => "en_US".to_owned(),
        "pt_BR" => "pt_BR".to_owned(),
        _ => format!("{language}_{}", language.to_uppercase()),
    };
    let has = |name: &str| {
        available.iter().any(|locale| {
            let (base, codeset) = locale.split_once('.').unwrap_or((locale, ""));
            base == name && matches!(codeset.to_lowercase().as_str(), "utf8" | "utf-8")
        })
    };
    let chosen = [country, region_of(layout)]
        .into_iter()
        .flatten()
        .map(|region| format!("{language}_{region}"))
        .find(|name| has(name))
        .unwrap_or(own);
    format!("{chosen}.UTF-8")
}

/// The system's locales (`locale -a`)
pub(super) fn available_locales() -> Vec<String> {
    std::process::Command::new("locale")
        .arg("-a")
        .stderr(std::process::Stdio::null())
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The country found from the network, when it was
pub(super) fn country() -> Option<String> {
    let country = std::fs::read_to_string(host::file(COUNTRY)).ok()?;
    let country = country.trim();
    (country.len() == 2 && country.bytes().all(|byte| byte.is_ascii_uppercase()))
        .then(|| country.to_owned())
}

/// A language of the list: its code ("pt_BR", "en") and its name in its
/// own words
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Speech {
    pub(super) code: &'static str,
    pub(super) name: &'static str,
}

/// Every language the apps speak, in the alphabetical order of their own
/// names (Deutsch, English, Español…)
pub(super) fn speeches() -> Vec<Speech> {
    let mut all: Vec<Speech> = std::iter::once(ENGLISH)
        .chain(
            LANGUAGES
                .iter()
                .map(|language| (language.code, language.name)),
        )
        .map(|(code, name)| Speech { code, name })
        .collect();
    all.sort_by_key(|speech| i18n::fold(speech.name));
    all
}

/// A language's name in its own words ("Français")
pub(super) fn name_of(code: &str) -> &'static str {
    speeches()
        .into_iter()
        .find(|speech| speech.code == code)
        .map_or(ENGLISH.1, |speech| speech.name)
}

/// What the live session speaks and types now: the language chosen on
/// the language screen (else the session's), and COSMIC's keyboard
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Current {
    pub(super) code: &'static str,
    pub(super) layout: Option<Layout>,
}

pub(super) fn current() -> Current {
    let chosen = system::tour_read(CHOSEN).unwrap_or_else(i18n::locale);
    let code = code_of_locale(&chosen);
    let xkb = system::cosmic_read("com.system76.CosmicComp", "xkb_config").unwrap_or_default();
    let (name, variant) = (ron_field(&xkb, "layout"), ron_field(&xkb, "variant"));
    // (COSMIC keeps a list, "ch,us": the first is the one in use)
    let name = name.split(',').next().unwrap_or_default();
    let variant = variant.split(',').next().unwrap_or_default();
    let layout = if name.is_empty() {
        None
    } else {
        layouts(code)
            .iter()
            .chain(
                speeches()
                    .into_iter()
                    .flat_map(|speech| layouts(speech.code)),
            )
            .find(|layout| layout.layout == name && layout.variant == variant)
            .copied()
    };
    Current { code, layout }
}

/// Every keyboard to choose from: the language's own first, then the
/// others in the order of their names, each set of keys once
pub(super) fn all_layouts(code: &str) -> Vec<Layout> {
    let mut others: Vec<Layout> = speeches()
        .into_iter()
        .flat_map(|speech| layouts(speech.code))
        .copied()
        .collect();
    others.sort_by_key(|layout| i18n::fold(i18n::tr_in(code, layout.name)));
    let mut all: Vec<Layout> = Vec::new();
    for layout in layouts(code).iter().copied().chain(others) {
        if !all.iter().any(|known| known.same(layout)) {
            all.push(layout);
        }
    }
    all
}

/// The language code of a locale ("fr_CH.UTF-8": fr, "pt_BR.UTF-8": pt_BR),
/// English when the apps do not speak it
pub(super) fn code_of_locale(locale: &str) -> &'static str {
    let base = locale.split(['.', '@']).next().unwrap_or_default();
    let language = base.split('_').next().unwrap_or_default();
    speeches()
        .into_iter()
        .map(|speech| speech.code)
        .find(|code| *code == base || code.split('_').next() == Some(language))
        .unwrap_or(ENGLISH.0)
}

/// A string field of COSMIC's RON settings (`layout: "ch"`)
fn ron_field<'a>(ron: &'a str, field: &str) -> &'a str {
    let Some(start) = ron.find(&format!("{field}: \"")) else {
        return "";
    };
    let rest = &ron[start + field.len() + 3..];
    rest.split('"').next().unwrap_or_default()
}

/// COSMIC's keyboard setting with a new layout: the person's other choices
/// kept (repeat, options), else COSMIC's defaults
fn xkb_config(before: Option<&str>, layout: Layout) -> String {
    let replace = |ron: &str, field: &str, value: &str| {
        let key = format!("{field}: \"");
        let start = ron.find(&key)? + key.len();
        let end = start + ron[start..].find('"')?;
        Some(format!("{}{value}{}", &ron[..start], &ron[end..]))
    };
    before
        .and_then(|ron| replace(ron, "layout", layout.layout))
        .and_then(|ron| replace(&ron, "variant", layout.variant))
        .unwrap_or_else(|| {
            format!(
                "(rules: \"\", model: \"\", layout: \"{}\", variant: \"{}\", options: None, repeat_delay: 600, repeat_rate: 25)",
                layout.layout, layout.variant
            )
        })
}

/// Types with a layout now: COSMIC's setting, which the compositor applies
/// at once
pub(super) fn type_with(layout: Layout) -> Result<(), String> {
    const ID: &str = "com.system76.CosmicComp";
    let before = system::cosmic_read(ID, "xkb_config");
    system::cosmic_write(ID, "xkb_config", &xkb_config(before.as_deref(), layout))
}

/// Keeps the keyboard for the system and the installer: localed (the
/// console too), and GNOME's setting that the installer also reads in a
/// live session
pub(super) fn keep_layout(layout: Layout) -> Result<(), String> {
    let source = if layout.variant.is_empty() {
        layout.layout.to_owned()
    } else {
        format!("{}+{}", layout.layout, layout.variant)
    };
    let sources = format!("[('xkb', '{source}')]");
    // (only for the installer: nothing to say when it is not there)
    let _ = run(
        "gsettings",
        &[
            "set",
            "org.gnome.desktop.input-sources",
            "sources",
            &sources,
        ],
    );
    let mut args = vec!["set-x11-keymap", layout.layout, "pc105"];
    if !layout.variant.is_empty() {
        args.push(layout.variant);
    }
    run("localectl", &args)
}

/// Keeps the language: for the desktop (CHOSEN), and for the system and
/// the installer (localed). An error when the desktop will not have it
pub(super) fn keep_language(locale: &str) -> Result<(), String> {
    let kept = system::tour_keep(CHOSEN, locale)
        .inspect_err(|error| eprintln!("Could not keep the language: {error}"))
        .map_err(|error| error.to_string());
    // (said on the error output: the desktop does not need it)
    let _ = run("localectl", &["set-locale", &format!("LANG={locale}")]);
    kept
}

/// Starts the trial session again, in the language kept
pub(super) fn restart_session() -> Result<(), String> {
    run("pkexec", &[RESTART])
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let error = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        eprintln!("{program} {}: {error}", args.join(" "));
        Err(error)
    }
}

/// Every layout's name, for the translation check
pub(super) fn texts() -> Vec<&'static str> {
    let mut texts = Vec::new();
    for speech in speeches() {
        for layout in layouts(speech.code) {
            if !texts.contains(&layout.name) {
                texts.push(layout.name);
            }
        }
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_keyboard_once_the_language_s_own_first() {
        for speech in speeches() {
            let all = all_layouts(speech.code);
            let own = layouts(speech.code);
            assert!(all.starts_with(own), "{}: {all:?}", speech.code);
            for (n, layout) in all.iter().enumerate() {
                assert!(
                    !all[n + 1..].iter().any(|other| other.same(*layout)),
                    "{}: {layout:?} twice",
                    speech.code
                );
            }
        }
        // An English speaker with a Swiss keyboard finds it too
        assert!(all_layouts("en").iter().any(|layout| layout.same(FR_CH)));
    }

    #[test]
    fn languages_in_the_order_of_their_names() {
        let names: Vec<&str> = speeches().iter().map(|speech| speech.name).collect();
        assert_eq!(
            names,
            [
                "Deutsch",
                "English",
                "Español",
                "Français",
                "Italiano",
                "Nederlands",
                "Polski",
                "Português"
            ]
        );
        assert_eq!(name_of("fr"), "Français");
        assert_eq!(name_of("xx"), "English");
    }

    #[test]
    fn every_language_has_its_layouts_then_english() {
        for speech in speeches() {
            let list = layouts(speech.code);
            assert!(!list.is_empty(), "{}", speech.code);
            if speech.code != "en" {
                assert_eq!(list.last(), Some(&US), "{}", speech.code);
            }
            for (i, layout) in list.iter().enumerate() {
                assert!(
                    !list[..i].contains(layout),
                    "{}: {layout:?} twice",
                    speech.code
                );
            }
        }
    }

    #[test]
    fn the_country_guesses_the_language_and_the_layout() {
        let guess = |country| {
            let code = language_of(country);
            (code, layout_for(code, Some(country)))
        };
        assert_eq!(guess("LU"), ("fr", FR_CH));
        assert_eq!(guess("BE"), ("fr", FR_BE));
        assert_eq!(guess("FR"), ("fr", FR));
        assert_eq!(guess("CH"), ("de", DE_CH));
        assert_eq!(guess("AT"), ("de", DE_AT));
        assert_eq!(guess("MX"), ("es", LATAM));
        assert_eq!(guess("ES"), ("es", ES));
        assert_eq!(guess("NL"), ("nl", US_INTL));
        assert_eq!(guess("PT"), ("pt_BR", PT));
        assert_eq!(guess("BR"), ("pt_BR", BR));
        assert_eq!(guess("GB"), ("en", UK));
        assert_eq!(guess("US"), ("en", US));
        assert_eq!(guess("JP"), ("en", US));
        // A language picked by hand, in a country that types it its way
        assert_eq!(layout_for("nl", Some("BE")), NL_BE);
        assert_eq!(layout_for("fr", None), FR);
        assert_eq!(layout_for("pl", Some("LU")), PL);
    }

    #[test]
    fn the_locale_follows_the_country_then_the_keyboard() {
        let available: Vec<String> = [
            "C.utf8",
            "fr_FR.utf8",
            "fr_CH.utf8",
            "fr_LU.utf8",
            "en_US.utf8",
            "en_GB.utf8",
            "pt_BR.utf8",
            "pt_PT.utf8",
        ]
        .map(str::to_owned)
        .to_vec();
        assert_eq!(locale("fr", Some("LU"), FR_CH, &available), "fr_LU.UTF-8");
        assert_eq!(locale("fr", Some("US"), FR_CH, &available), "fr_CH.UTF-8");
        assert_eq!(locale("fr", None, FR, &available), "fr_FR.UTF-8");
        assert_eq!(locale("fr", None, US, &available), "fr_FR.UTF-8");
        assert_eq!(locale("en", None, UK, &available), "en_GB.UTF-8");
        assert_eq!(locale("pt_BR", Some("PT"), PT, &available), "pt_PT.UTF-8");
        assert_eq!(locale("pt_BR", None, BR, &available), "pt_BR.UTF-8");
        // (not known: the language's own)
        assert_eq!(locale("de", Some("CH"), DE_CH, &[]), "de_DE.UTF-8");
        assert_eq!(locale("nl", Some("NL"), US_INTL, &[]), "nl_NL.UTF-8");
    }

    #[test]
    fn locales_name_their_language() {
        assert_eq!(code_of_locale("fr_CH.UTF-8"), "fr");
        assert_eq!(code_of_locale("pt_PT.UTF-8"), "pt_BR");
        assert_eq!(code_of_locale("pt_BR.UTF-8"), "pt_BR");
        assert_eq!(code_of_locale("en_US.UTF-8"), "en");
        assert_eq!(code_of_locale("ja_JP.UTF-8"), "en");
        assert_eq!(code_of_locale(""), "en");
    }

    #[test]
    fn the_keyboard_setting_keeps_the_rest() {
        let before = "(rules: \"\", model: \"pc105\", layout: \"us\", variant: \"\", options: Some(\"compose:ralt\"), repeat_delay: 300, repeat_rate: 40)";
        let after = xkb_config(Some(before), FR_CH);
        assert_eq!(
            after,
            "(rules: \"\", model: \"pc105\", layout: \"ch\", variant: \"fr\", options: Some(\"compose:ralt\"), repeat_delay: 300, repeat_rate: 40)"
        );
        assert_eq!(ron_field(&after, "layout"), "ch");
        assert_eq!(ron_field(&after, "variant"), "fr");
        let fresh = xkb_config(None, US);
        assert!(fresh.contains("layout: \"us\", variant: \"\""), "{fresh}");
        assert!(fresh.contains("repeat_rate: 25"));
    }
}
