// The first steps tour: texts with keyboard shortcuts, the keys drawn as
// keycaps ("Super + A")

use super::*;

/// Names of keys found in the texts (and their translations), drawn as
/// keyboard keys when they are part of a combination such as "Super + A"
pub(super) const KEY_NAMES: &[&str] = &[
    "Super", "Alt", "Ctrl", "Strg", "Shift", "Maj", "Umschalt", "Mayús", "Maiusc", "Tab", "Esc",
    "Escape", "Échap", "Enter", "Print", "F1", "←", "↑", "↓", "→",
];

/// Keys named alone in a sentence ("Press Super", "or the Print Screen
/// key"), drawn as keys all the same, as each language names them. Not
/// the names that are also words ("Espace", "Delete"): the tests list
/// the texts where these are found.
pub(super) const ALONE: &[&str] = &[
    "Super",
    "Ctrl",
    "Strg",
    "Enter",
    "Entrée",
    "Eingabe",
    "Intro",
    "Invio",
    "Escape",
    "Esc",
    "Échap",
    "Print Screen",
    "Impr. écran",
    "Impr Pant",
    "Druck",
    "Stamp",
];

/// A key of `ALONE` at the start of these words: the key, how many words
/// it takes, and what follows it in its last word (punctuation)
fn alone<'s>(words: &[&'s str]) -> Option<(&'static str, usize, &'s str)> {
    ALONE.iter().find_map(|key| {
        let names: Vec<&str> = key.split(' ').collect();
        let last = words.get(names.len() - 1)?;
        let trimmed = last.trim_end_matches(PUNCTUATION);
        let matches = words[..names.len() - 1] == names[..names.len() - 1]
            && trimmed == names[names.len() - 1];
        matches.then(|| (*key, names.len(), &last[trimmed.len()..]))
    })
}

pub(super) fn is_key(word: &str) -> bool {
    KEY_NAMES.contains(&word) || (word.chars().count() == 1 && !matches!(word, "+" | "/" | "…"))
}

/// The pieces of a line: plain words, and key combinations (their keys)
#[derive(Debug, PartialEq)]
pub(super) enum Piece<'s> {
    Word(&'s str),
    Keys(Vec<&'s str>),
}

/// What may follow a key in the same word ("Super + W." or, in French, a
/// no-break space and ":"). Drawn against the key, never apart
const PUNCTUATION: [char; 7] = [',', '.', ':', ';', ')', '\u{a0}', '\u{202f}'];

pub(super) fn pieces(line: &str) -> Vec<Piece<'_>> {
    let words: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
    let mut pieces = Vec::new();
    let mut i = 0;
    while i < words.len() {
        // A key, then "+" and a key, maybe more: a combination
        let strip = |word: &str| -> usize {
            let trimmed = word.trim_end_matches(PUNCTUATION);
            let key = if trimmed.is_empty() { word } else { trimmed };
            key.len()
        };
        let starts = is_key(words[i])
            && words.get(i + 1) == Some(&"+")
            && words
                .get(i + 2)
                .is_some_and(|next| is_key(&next[..strip(next)]));
        if !starts {
            if let Some((key, taken, rest)) = alone(&words[i..]) {
                pieces.push(Piece::Keys(vec![key]));
                if !rest.is_empty() {
                    pieces.push(Piece::Word(rest));
                }
                i += taken;
                continue;
            }
            pieces.push(Piece::Word(words[i]));
            i += 1;
            continue;
        }
        let mut keys = vec![words[i]];
        let mut rest = None;
        i += 1;
        while words.get(i) == Some(&"+") {
            let Some(next) = words.get(i + 1) else { break };
            let len = strip(next);
            if !is_key(&next[..len]) {
                break;
            }
            keys.push(&next[..len]);
            i += 2;
            if len < next.len() {
                rest = Some(&next[len..]);
                break;
            }
            // Arrows or a range after the last "+": "← ↑ ↓ →", "1 … 9"
            while rest.is_none()
                && words.get(i).is_some_and(|word| {
                    matches!(*word, "←" | "↑" | "↓" | "→" | "…")
                        || (keys.last().is_some_and(|last| *last == "…")
                            && word.chars().all(|c| c.is_ascii_digit()))
                })
            {
                keys.push(words[i]);
                i += 1;
            }
        }
        pieces.push(Piece::Keys(keys));
        if let Some(rest) = rest {
            pieces.push(Piece::Word(rest));
        }
    }
    pieces
}

/// A combination of keys: "Super + A" as two keys joined by "+"
pub(super) fn key_combo<'a, M: 'a>(keys: &[&'a str]) -> Element<'a, M> {
    let mut row = widget::row::with_capacity(keys.len() * 2)
        .spacing(3)
        .align_y(Alignment::Center);
    let mut previous: Option<&str> = None;
    for key in keys {
        // "+" between the keys, but not inside a group of arrows or a range
        let grouped = previous.is_some_and(|p| matches!(p, "←" | "↑" | "↓" | "→" | "…"))
            || matches!(*key, "↑" | "↓" | "→" | "…")
            || previous == Some("…");
        if previous.is_some() && !grouped {
            row = row.push(crate::style::between_keys("+"));
        }
        row = row.push(if *key == "…" {
            crate::style::between_keys("…").into()
        } else {
            crate::style::keycap(key)
        });
        previous = Some(key);
    }
    row.into()
}

/// The pieces of a line as widgets: words drawn by `word`, keys as keys,
/// and the punctuation right after a key against it
fn drawn<'a, M: 'a>(
    line: &'a str,
    word: impl Fn(&'a str) -> Element<'a, M>,
) -> Vec<Element<'a, M>> {
    let mut out = Vec::new();
    let mut pieces = pieces(line).into_iter().peekable();
    while let Some(piece) = pieces.next() {
        match piece {
            Piece::Word(text) => out.push(word(text)),
            Piece::Keys(keys) => {
                let after = pieces.next_if(
                    |next| matches!(next, Piece::Word(text) if text.starts_with(PUNCTUATION)),
                );
                out.push(match after {
                    Some(Piece::Word(text)) => widget::row::with_capacity(2)
                        .spacing(1)
                        .align_y(Alignment::Center)
                        .push(key_combo(&keys))
                        .push(word(text))
                        .into(),
                    _ => key_combo(&keys),
                });
            }
        }
    }
    out
}

/// A row's title. "A → B" shows A, an arrow and B, and keys as keys
pub(super) fn title_line<'a>(title: &'a str) -> Element<'a, Message> {
    let part = |part: &'a str| -> Element<'a, Message> {
        if !pieces(part)
            .iter()
            .any(|piece| matches!(piece, Piece::Keys(_)))
        {
            return text::heading(part).into();
        }
        widget::row::with_children(drawn(part, |word| text::heading(word).into()))
            .spacing(4)
            .align_y(Alignment::Center)
            .into()
    };
    match title.split_once(" → ") {
        Some((from, to)) => widget::row::with_capacity(3)
            .spacing(8)
            .align_y(Alignment::Center)
            .push(part(from))
            .push(widget::icon::from_name("go-next-symbolic").size(16))
            .push(part(to))
            .into(),
        None => part(title),
    }
}

/// A caption where key combinations show as keys. Each line of the text is
/// a line on screen, and long lines wrap between words
pub(crate) fn with_keys<'a, M: Clone + 'static>(caption: &'a str) -> Element<'a, M> {
    keys_aligned(caption, Alignment::Start)
}

/// The same, each line centered (the notes under the pages)
pub(super) fn with_keys_centered<'a>(caption: &'a str) -> Element<'a, Message> {
    keys_aligned(caption, Alignment::Center)
}

fn keys_aligned<'a, M: Clone + 'static>(caption: &'a str, align: Alignment) -> Element<'a, M> {
    if !caption
        .lines()
        .any(|line| pieces(line).iter().any(|p| matches!(p, Piece::Keys(_))))
    {
        return dim_caption(caption)
            .wrapping(Wrapping::Word)
            .align_x(align)
            .into();
    }
    caption
        .lines()
        .fold(
            widget::column::with_capacity(2).spacing(4).align_x(align),
            |column, line| {
                let words = drawn(line, |word| dim_caption(word).into());
                column.push(
                    widget::flex_row(words)
                        .column_spacing(4)
                        .row_spacing(4)
                        .align_items(Alignment::Center),
                )
            },
        )
        .width(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::{Piece, pieces};

    #[test]
    fn key_combinations() {
        use Piece::{Keys, Word};
        assert_eq!(pieces("Super + A"), vec![Keys(vec!["Super", "A"])]);
        assert_eq!(
            pieces("Screen reader: Super + Alt + S"),
            vec![
                Word("Screen"),
                Word("reader:"),
                Keys(vec!["Super", "Alt", "S"])
            ]
        );
        assert_eq!(
            pieces("Tiling: Super + Y. The app"),
            vec![
                Word("Tiling:"),
                Keys(vec!["Super", "Y"]),
                Word("."),
                Word("The"),
                Word("app")
            ]
        );
        assert_eq!(
            pieces("Super + = and Super + -"),
            vec![
                Keys(vec!["Super", "="]),
                Word("and"),
                Keys(vec!["Super", "-"])
            ]
        );
        assert_eq!(
            pieces("Super + ← ↑ ↓ →"),
            vec![Keys(vec!["Super", "←", "↑", "↓", "→"])]
        );
        assert_eq!(
            pieces("Super + 1 … 9"),
            vec![Keys(vec!["Super", "1", "…", "9"])]
        );
        assert_eq!(
            pieces("Super + Ctrl + flèches"),
            vec![Keys(vec!["Super", "Ctrl"]), Word("+"), Word("flèches")]
        );
        assert_eq!(
            pieces("Every shortcut: Super + F1."),
            vec![
                Word("Every"),
                Word("shortcut:"),
                Keys(vec!["Super", "F1"]),
                Word(".")
            ]
        );
        // French: a no-break space before the colon
        assert_eq!(
            pieces("Super + W\u{a0}: un bureau"),
            vec![
                Keys(vec!["Super", "W"]),
                Word("\u{a0}:"),
                Word("un"),
                Word("bureau")
            ]
        );
        assert_eq!(
            pieces("Press Super, type"),
            vec![Word("Press"), Keys(vec!["Super"]), Word(","), Word("type")]
        );
        // The screenshot key, alone
        assert_eq!(
            pieces("Super + Shift + S, or the Print Screen key."),
            vec![
                Keys(vec!["Super", "Shift", "S"]),
                Word(","),
                Word("or"),
                Word("the"),
                Keys(vec!["Print Screen"]),
                Word("key.")
            ]
        );
        assert_eq!(
            pieces("Ou la touche Impr. écran\u{a0}: tout l’écran"),
            vec![
                Word("Ou"),
                Word("la"),
                Word("touche"),
                Keys(vec!["Impr. écran"]),
                Word("\u{a0}:"),
                Word("tout"),
                Word("l’écran")
            ]
        );
        assert_eq!(
            pieces("die Taste Druck."),
            vec![Word("die"), Word("Taste"), Keys(vec!["Druck"]), Word(".")]
        );
        assert_eq!(pieces("Print"), vec![Word("Print")]);
    }

    /// A key named alone is drawn as a key, so its name must not be a word
    /// of the texts too ("Super!", "unter Druck"): the texts where one is
    /// found, in English or in a translation, are these
    #[test]
    fn keys_alone_only_where_named() {
        const NAMED: &[&str] = &[
            "Super is the key with the Windows logo on most keyboards.",
            "Press Super, type the name of an app, then Enter.",
            "Super + Shift + S, or the Print Screen key.",
            "Or the Print Screen key: the whole screen, a window or an area.",
            "The button next to it, or the Super key (the one with the Windows logo): type the name of an app, then Enter.",
            "Windows key → the Super key",
            "Spotlight → the Super key",
            "Super opens the launcher: type the name of an app.",
            "Command key → Ctrl, most of the time",
            "Escape closes this window.",
            // Missions: the steps and the keys' labels
            "Press Super, Shift and S together.",
            "Press Super and Escape together.",
            "Press F2, type Saturn, then press Enter.",
            "Type your password, then press Enter, to come back.",
            "Ctrl",
            "Escape",
            "Enter",
        ];
        let alone = |text: &str| {
            text.lines().any(|line| {
                pieces(line)
                    .iter()
                    .any(|piece| matches!(piece, Piece::Keys(keys) if keys.len() == 1))
            })
        };
        let mut found = Vec::new();
        for (lang, catalog) in &crate::tour_pages::text_width::catalogs("po") {
            for (id, translation) in catalog {
                let english = crate::i18n::without_context(id);
                for text in [english, translation.as_str()] {
                    if alone(text) && !NAMED.contains(&english) {
                        found.push(format!("{lang}: {text}"));
                    }
                }
            }
        }
        assert!(found.is_empty(), "drawn as keys: {found:#?}");
    }
}
