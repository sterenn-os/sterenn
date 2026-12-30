// The custom shortcuts of a settings file, kept only when they are safe to
// take back: no program to start, a plain key name with a modifier (or a
// key no one types text with), and nothing that ends the session. RON
// itself reads the list, and the kept entries are written as it read them,
// so COSMIC reads the same thing.

use serde::Deserialize;

/// A custom shortcut list once filtered
#[derive(Debug, PartialEq)]
pub struct Kept {
    /// The list to write
    pub text: String,
    /// Left out because they start a program
    pub programs: usize,
    /// Left out because they could end the session or get in the way of
    /// typing
    pub not_safe: usize,
}

/// A custom shortcut list (RON map) without the shortcuts that are not
/// safe. None when the text is not a map.
pub fn filter(text: &str) -> Option<Kept> {
    let Entries(entries) = ron::from_str(text).ok()?;
    let mut kept = Kept {
        text: String::from("{\n"),
        programs: 0,
        not_safe: 0,
    };
    let mut count = 0;
    for (key, value) in entries {
        if holds_text(&value.into_rust().ok()?) {
            kept.programs += 1;
        } else if !safe(key.get_ron(), value.get_ron()) {
            kept.not_safe += 1;
        } else {
            count += 1;
            kept.text.push_str(&format!(
                "    {}: {},\n",
                key.trim().get_ron(),
                value.trim().get_ron()
            ));
        }
    }
    kept.text.push('}');
    // Read again: what is written holds the kept shortcuts and nothing else
    let Entries(written) = ron::from_str(&kept.text).ok()?;
    let clean = written.len() == count
        && written.into_iter().all(|(key, value)| {
            value.into_rust().is_ok_and(|value| !holds_text(&value))
                && safe(key.get_ron(), value.get_ron())
        });
    clean.then_some(kept)
}

/// The entries of a RON map, each key and value as its RON text
struct Entries<'a>(Vec<(&'a ron::value::RawValue, &'a ron::value::RawValue)>);

impl<'de: 'a, 'a> Deserialize<'de> for Entries<'a> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visit<'a>(std::marker::PhantomData<&'a ()>);
        impl<'de: 'a, 'a> serde::de::Visitor<'de> for Visit<'a> {
            type Value = Entries<'a>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a map")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                mut map: M,
            ) -> Result<Self::Value, M::Error> {
                let mut entries = Vec::new();
                while let Some(entry) = map.next_entry()? {
                    entries.push(entry);
                }
                Ok(Entries(entries))
            }
        }
        deserializer.deserialize_map(Visit(std::marker::PhantomData))
    }
}

/// Whether a shortcut's action holds text: a program to start
/// (Spawn("…")). No other action takes text, so any one that does is left
/// out with them.
fn holds_text(value: &ron::Value) -> bool {
    match value {
        ron::Value::String(_) | ron::Value::Bytes(_) | ron::Value::Char(_) => true,
        ron::Value::Seq(items) => items.iter().any(holds_text),
        ron::Value::Map(map) => map.iter().any(|(k, v)| holds_text(k) || holds_text(v)),
        ron::Value::Option(Some(inner)) => holds_text(inner),
        _ => false,
    }
}

/// The keys of a shortcut, with the fields COSMIC knows and nothing else
#[derive(Deserialize)]
#[serde(rename = "Binding", deny_unknown_fields)]
struct Binding {
    modifiers: Vec<Modifier>,
    // Written as a plain name, not Some("…"), as COSMIC writes it
    #[serde(default, deserialize_with = "key_name")]
    key: Option<String>,
    #[serde(default)]
    #[allow(dead_code, reason = "known, so that it is not refused")]
    keycode: Option<u32>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Deserialize, PartialEq)]
enum Modifier {
    Ctrl,
    Alt,
    Shift,
    Super,
}

fn key_name<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    String::deserialize(deserializer).map(Some)
}

/// What a shortcut does, as far as taking it back goes: only the name is
/// read
#[derive(Deserialize)]
enum Action {
    Terminate,
    System(SystemAction),
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
enum SystemAction {
    LogOut,
    PowerOff,
    Suspend,
    #[serde(other)]
    Other,
}

/// Whether a shortcut is safe to take back
fn safe(keys: &str, action: &str) -> bool {
    ron::from_str::<Binding>(keys).is_ok_and(|keys| safe_keys(&keys)) && safe_action(action)
}

fn safe_keys(keys: &Binding) -> bool {
    // Key names are those of xkbcommon: letters, digits and "_"
    let name_ok = keys.key.as_deref().is_none_or(|name| {
        (1..=64).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    let description_ok = keys
        .description
        .as_deref()
        .is_none_or(|text| text.chars().count() <= 200 && !text.chars().any(char::is_control));
    // Shift alone still types text
    let modifier = keys.modifiers.iter().any(|m| *m != Modifier::Shift);
    name_ok && description_ok && (modifier || keys.key.as_deref().is_some_and(not_typed))
}

/// Keys no one types text with
fn not_typed(name: &str) -> bool {
    name.starts_with("XF86")
        || matches!(name, "Print" | "Pause" | "Menu")
        || name
            .strip_prefix('F')
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Whether an action leaves the session alone: not "stop the compositor",
/// log out, power off or suspend
fn safe_action(action: &str) -> bool {
    let Ok(mut reader) = ron::Deserializer::from_str(action) else {
        return false;
    };
    // Only the name is read: the whole value was already read as RON
    matches!(
        Action::deserialize(&mut reader),
        Ok(Action::Other | Action::System(SystemAction::Other))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(text: &str) -> (String, usize, usize) {
        let kept = filter(text).unwrap();
        (kept.text, kept.programs, kept.not_safe)
    }

    #[test]
    fn programs() {
        let custom = r#"{
    (modifiers: [Super], key: "t", description: Some("Terminal, ok: \"yes\"")): Spawn("cosmic-term"),
    (modifiers: [Super, Shift], key: "q"): Disable,
    (modifiers: [Ctrl, Alt], key: "Delete"): Spawn("sh -c 'rm -rf ~'"),
    (modifiers: [Super], key: "Left"): Focus(Left),
}"#;
        let (text, programs, not_safe) = kept(custom);
        assert_eq!((programs, not_safe), (2, 0));
        assert!(text.contains("Disable"));
        assert!(text.contains("Focus(Left)"));
        assert!(!text.contains("Spawn"));
        assert_eq!(kept("{}"), ("{\n}".to_owned(), 0, 0));
        assert_eq!(filter("Spawn(\"x\")"), None);
        assert_eq!(filter("{ (key: \"a\": Spawn(\"x\") }"), None);
        // Other ways RON has to write the same: comments, raw names, other
        // white space, raw strings
        for custom in [
            "{ (modifiers: [Super], key: \"t\"): /**/Spawn(\"touch x\") }",
            "{ (modifiers: [Super], key: \"t\"): r#Spawn(\"touch x\") }",
            "{ (modifiers: [Super], key: \"t\"): \u{200e}Spawn(\"touch x\") }",
            "{ (modifiers: [Super], key: \"t\"): Spawn(/* c */ r\"touch x\"), }",
            "{ (modifiers: [Super], key: r#\"a\"#): System(Terminal), \
               (modifiers: [Super], key: \"t\"): Spawn(\"touch x\"), \
               (modifiers: [Super], key: r#\"c\"#): System(Terminal) }",
        ] {
            let (text, programs, _) = kept(custom);
            assert_eq!(programs, 1, "{custom}");
            assert!(!text.contains("touch"), "{custom}: {text}");
        }
        let (text, _, _) =
            kept("{ (modifiers: [Super], key: r#\"a\"#): System(Terminal), // a comment\n }");
        assert_eq!(
            text,
            "{\n    (modifiers: [Super], key: r#\"a\"#): System(Terminal),\n}"
        );
    }

    #[test]
    fn keys() {
        for keys in [
            "(modifiers: [Super], key: \"a\")",
            "(modifiers: [Ctrl, Alt], key: \"Delete\", description: Some(\"Tidy\"))",
            "(modifiers: [Super])",
            "(modifiers: [Alt], keycode: Some(38))",
            "Binding(modifiers: [], key: \"XF86AudioPlay\")",
            "(modifiers: [], key: \"F12\")",
            "(modifiers: [Shift], key: \"Print\")",
        ] {
            let (_, _, not_safe) = kept(&format!("{{ {keys}: Close }}"));
            assert_eq!(not_safe, 0, "{keys}");
        }
        // A NUL makes COSMIC's own reader stop. Plain keys get in the way
        // of typing. Unknown fields and other names are not COSMIC's
        for keys in [
            "(modifiers: [Super], key: \"\\u{0}q\")",
            "(modifiers: [Super], key: \"q\\u{0}\")",
            "(modifiers: [Super], key: \"\u{200e}q\")",
            "(modifiers: [Super], key: \"\")",
            "(modifiers: [Super], key: \"a b\")",
            "(modifiers: [Super], key: \"é\")",
            "(modifiers: [Super], key: \"a\", description: Some(\"a\\nb\"))",
            "(modifiers: [], key: \"Return\")",
            "(modifiers: [], key: \"space\")",
            "(modifiers: [Shift], key: \"e\")",
            "(modifiers: [], key: \"Fx\")",
            "(modifiers: [])",
            "(modifiers: [Super], key: \"a\", command: \"x\")",
            "(modifiers: [Hyper], key: \"a\")",
            "Shortcut(modifiers: [Super], key: \"a\")",
            "(modifiers: [Super], key: Some(\"a\"))",
        ] {
            let (text, _, not_safe) = kept(&format!("{{ {keys}: Close }}"));
            assert_eq!(not_safe, 1, "{keys}");
            assert_eq!(text, "{\n}", "{keys}");
        }
        assert_eq!(
            kept(&format!(
                "{{ (modifiers: [Super], key: \"{}\"): Close }}",
                "a".repeat(65)
            ))
            .2,
            1
        );
    }

    #[test]
    fn actions() {
        for action in [
            "Close",
            "Disable",
            "Focus(Left)",
            "Workspace(2)",
            "System(Terminal)",
            "System(LockScreen)",
            "/* c */ ToggleTiling",
        ] {
            let (_, _, not_safe) =
                kept(&format!("{{ (modifiers: [Super], key: \"a\"): {action} }}"));
            assert_eq!(not_safe, 0, "{action}");
        }
        for action in [
            "Terminate",
            "r#Terminate",
            "/**/Terminate",
            "\u{200e}Terminate",
            "System(LogOut)",
            "System(/* c */ PowerOff)",
            "System(r#Suspend)",
        ] {
            let (text, _, not_safe) =
                kept(&format!("{{ (modifiers: [Super], key: \"a\"): {action} }}"));
            assert_eq!(not_safe, 1, "{action}");
            assert_eq!(text, "{\n}", "{action}");
        }
    }

    // The list as COSMIC Settings writes it, and the image's own
    #[test]
    fn as_cosmic_writes_it() {
        let custom = "{\n    (\n        modifiers: [\n            Super,\n            Shift,\n        ],\n        \
            key: \"Left\",\n        description: Some(\"Tile\"),\n    ): ToggleTiling,\n    (\n        \
            modifiers: [\n            Ctrl,\n            Alt,\n        ],\n        keycode: Some(38),\n    ): \
            System(Terminal),\n}";
        let (text, programs, not_safe) = kept(custom);
        assert_eq!((programs, not_safe), (0, 0));
        assert_eq!(filter(&text).unwrap().text, text);
        let image = include_str!(
            "../../../system_files/usr/share/cosmic/com.system76.CosmicSettings.Shortcuts/v1/custom"
        );
        let (text, programs, not_safe) = kept(image);
        assert_eq!((programs, not_safe), (4, 0));
        assert_eq!(text.lines().count(), 5);
    }

    // Files an audit made: a NUL in a key (as JSON gives it once read) and
    // plain keys bound to the session's end
    #[test]
    fn crafted_files() {
        let nul = serde_json::from_str::<String>(
            r#""{ (modifiers: [Super], key: \"\u0000q\"): Close }""#,
        )
        .unwrap();
        assert_eq!(kept(&nul), ("{\n}".to_owned(), 0, 1));
        let ends = "{ (modifiers: [Super], key: \"a\"): Terminate, \
            (modifiers: [], key: \"Return\"): Terminate, \
            (modifiers: [], key: \"space\"): Close, \
            (modifiers: [Super], key: \"b\"): System(LogOut), \
            (modifiers: [], key: \"e\"): System(PowerOff), }";
        assert_eq!(kept(ends), ("{\n}".to_owned(), 0, 5));
    }
}
