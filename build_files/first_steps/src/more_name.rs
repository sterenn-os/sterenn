// The computer's name, at the top of Your computer (tools_menu.rs): the
// name other devices see on the network and in Bluetooth, and Rename…,
// which opens a dialog over the page, so that nothing on it moves while
// the name is typed. People type the name they want ("Léa's laptop"). A
// computer's name on the network only holds letters without accents,
// digits and dashes, so what will be saved ("Leas-laptop") shows under the
// field before Save. Save asks for the administrator password once
// (pkexec, sterenn-tools-helper hostname), which sets the name as COSMIC
// Settings' "Device name" does (the static hostname, through
// systemd-hostnamed, which also renames the running system): both always
// show the same name.

use super::{Message, Page, refresh};
use crate::common::fill;
use crate::failure::{Failed, Outcome};
use crate::i18n::tr;
use cosmic::Apply;
use cosmic::app::Task;
use cosmic::iced::Length;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget;
use cosmic::{Element, theme};

/// The longest name, well under the 63 characters of a hostname: it shows
/// whole at the top of Your computer and in the lists of other devices
const MAX_LENGTH: usize = 30;

/// The room under the field for what will be saved: two lines, so that
/// the dialog keeps its size as the name is typed
const NOTE_HEIGHT: f32 = 36.0;

pub const TEXTS: &[&str] = &[
    "This computer’s name on the network and in Bluetooth.",
    "Rename…",
    "Rename this computer",
    "Type its new name.",
    "It will be called {}.",
    "It will be called {}: no spaces or accents, for the network.",
    "It will be called {}: no spaces or accents, 30 characters at most.",
    "Use at least one letter or digit.",
];

#[derive(Clone, Debug)]
pub enum NameMessage {
    /// Rename…: the dialog opens, its field empty, the name as its
    /// placeholder
    Open,
    Input(String),
    Cancel,
    Save,
    Done(Outcome),
}

/// The dialog's field, while it is open, and whether Save runs
#[derive(Default)]
pub struct NameView {
    typed: Option<String>,
    saving: bool,
}

impl NameView {
    /// The dialog open with a name typed (the image's screenshot test)
    pub fn preview(typed: &str) -> Self {
        NameView {
            typed: Some(typed.to_owned()),
            saving: false,
        }
    }

    /// Whether the dialog is open (Rename… pressed)
    pub fn is_open(&self) -> bool {
        self.typed.is_some()
    }

    /// Whether the new name is being saved (the password prompt)
    pub fn is_saving(&self) -> bool {
        self.saving
    }
}

fn field_id() -> widget::Id {
    widget::Id::new("computer-name")
}

/// The ASCII letters of a letter with an accent, or of a ligature, of the
/// languages written with the Latin alphabet. None for anything else
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'À' | 'Á' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => "A",
        'æ' => "ae",
        'Æ' => "AE",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'Ç' | 'Ć' | 'Ĉ' | 'Ċ' | 'Č' => "C",
        'ď' | 'đ' | 'ð' => "d",
        'Ď' | 'Đ' | 'Ð' => "D",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'È' | 'É' | 'Ê' | 'Ë' | 'Ē' | 'Ĕ' | 'Ė' | 'Ę' | 'Ě' => "E",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'Ĝ' | 'Ğ' | 'Ġ' | 'Ģ' => "G",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'į' | 'ı' => "i",
        'Ì' | 'Í' | 'Î' | 'Ï' | 'Ĩ' | 'Ī' | 'Į' | 'İ' => "I",
        'ĺ' | 'ļ' | 'ľ' | 'ł' => "l",
        'Ĺ' | 'Ļ' | 'Ľ' | 'Ł' => "L",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'Ñ' | 'Ń' | 'Ņ' | 'Ň' => "N",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ő' => "o",
        'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ö' | 'Ø' | 'Ō' | 'Ő' => "O",
        'œ' => "oe",
        'Œ' => "OE",
        'ŕ' | 'ř' => "r",
        'Ŕ' | 'Ř' => "R",
        'ś' | 'ş' | 'š' | 'ș' => "s",
        'Ś' | 'Ş' | 'Š' | 'Ș' => "S",
        'ß' => "ss",
        'ţ' | 'ť' | 'ț' => "t",
        'Ţ' | 'Ť' | 'Ț' => "T",
        'þ' => "th",
        'Þ' => "TH",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ů' | 'ű' | 'ų' => "u",
        'Ù' | 'Ú' | 'Û' | 'Ü' | 'Ũ' | 'Ū' | 'Ů' | 'Ű' | 'Ų' => "U",
        'ý' | 'ÿ' => "y",
        'Ý' | 'Ÿ' => "Y",
        'ź' | 'ż' | 'ž' => "z",
        'Ź' | 'Ż' | 'Ž' => "Z",
        _ => return None,
    })
}

/// The name saved for the one typed: its letters without their accents
/// and its digits, a dash for each run of anything else (spaces,
/// punctuation, other alphabets), apostrophes left out, at most 30
/// characters: "Léa's laptop" gives "Leas-laptop". Empty when nothing is
/// left. What systemd and COSMIC Settings accept as a name, with no dot.
pub fn network_name(typed: &str) -> String {
    shorten(&full_name(typed))
}

/// The same at any length
fn full_name(typed: &str) -> String {
    let mut name = String::new();
    let mut dash = false;
    for c in typed.chars() {
        let mut buffer = [0; 4];
        let letters = if c.is_ascii_alphanumeric() {
            &*c.encode_utf8(&mut buffer)
        } else if let Some(letters) = plain(c) {
            letters
        } else {
            if !matches!(c, '\'' | '’' | 'ʼ') {
                dash = true;
            }
            continue;
        };
        if dash && !name.is_empty() {
            name.push('-');
        }
        dash = false;
        name.push_str(letters);
    }
    name
}

/// At most MAX_LENGTH characters, cut after a word when the name is long
/// enough not to lose most of it: "Portable-de-Lea-bureau-du-deuxieme"
/// gives "Portable-de-Lea-bureau-du"
fn shorten(name: &str) -> String {
    // (letters without accents, digits and dashes: one byte each)
    let Some(cut) = name.get(..MAX_LENGTH) else {
        return name.to_owned();
    };
    let cut = match cut.rsplit_once('-') {
        _ if name[MAX_LENGTH..].starts_with('-') => cut,
        Some((words, _)) if words.len() >= MAX_LENGTH / 2 => words,
        _ => cut,
    };
    cut.trim_end_matches('-').to_owned()
}

/// The computer's name as the system uses it now
pub fn read() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname")
        .map(|name| name.trim().to_owned())
        .unwrap_or_default()
}

impl Page {
    pub(super) fn name_update(&mut self, message: NameMessage) -> Task<Message> {
        match message {
            NameMessage::Open => {
                self.name.typed = Some(String::new());
                return widget::text_input::focus(field_id());
            }
            NameMessage::Input(typed) => {
                if !self.name.saving {
                    self.name.typed = Some(typed);
                }
            }
            NameMessage::Cancel => {
                if !self.name.saving {
                    self.name.typed = None;
                }
            }
            NameMessage::Save => {
                let Some(typed) = &self.name.typed else {
                    return Task::none();
                };
                let name = network_name(typed);
                if name.is_empty() || self.name.saving {
                    return Task::none();
                }
                if self.computer_name() == name {
                    self.name.typed = None;
                    return Task::none();
                }
                self.name.saving = true;
                let args = vec![super::TOOLS_HELPER.to_owned(), "hostname".to_owned(), name];
                return Task::perform(crate::failure::run("pkexec", args, None), |result| {
                    cosmic::Action::App(Message::Name(NameMessage::Done(result)))
                });
            }
            NameMessage::Done(result) => {
                self.name.saving = false;
                match result {
                    // The password prompt dismissed: the dialog stays as it
                    // was
                    None => return Task::none(),
                    Some(Err(failure)) => {
                        self.failed = Some(Failed::new(
                            tr("Rename this computer"),
                            failure,
                            Message::Name(NameMessage::Save),
                        ));
                    }
                    Some(Ok(())) => {
                        self.name.typed = None;
                        // (the new name at once: the rest of the state takes
                        // a moment)
                        let name = read();
                        if let Some(state) = &mut self.state {
                            state.name.clone_from(&name);
                        }
                        self.present.name = name;
                    }
                }
                return refresh(Message::State);
            }
        }
        Task::none()
    }

    /// The computer's name as the system uses it now: read before the
    /// first frame, then with the rest of the state
    pub fn computer_name(&self) -> &str {
        self.state
            .as_ref()
            .map_or(self.present.name.as_str(), |state| state.name.as_str())
    }

    /// Whether Rename's dialog is open (Escape closes it first)
    pub fn is_renaming(&self) -> bool {
        self.name.is_open()
    }

    /// Rename's dialog: the field, empty, the name as its placeholder, and
    /// what will be saved under it. While the password is asked, the field
    /// and the buttons wait.
    pub(super) fn name_dialog(&self) -> Option<Element<'_, Message>> {
        let typed = self.name.typed.as_ref()?;
        let saving = self.name.saving;
        let full = full_name(typed);
        let name = shorten(&full);
        let note = if typed.trim().is_empty() {
            tr("Type its new name.").to_owned()
        } else if name.is_empty() {
            tr("Use at least one letter or digit.").to_owned()
        } else if name.len() < full.len() {
            fill(
                tr("It will be called {}: no spaces or accents, 30 characters at most."),
                &name,
            )
        } else if name == typed.trim() {
            fill(tr("It will be called {}."), &name)
        } else {
            fill(
                tr("It will be called {}: no spaces or accents, for the network."),
                &name,
            )
        };
        let mut field = crate::style::text_field(self.computer_name(), typed).id(field_id());
        if !saving {
            field = field
                .on_input(|typed| Message::Name(NameMessage::Input(typed)))
                .on_submit(|_| Message::Name(NameMessage::Save));
        }
        let note = crate::style::dim_caption(note)
            .wrapping(Wrapping::Word)
            .apply(widget::container)
            .height(Length::Fixed(NOTE_HEIGHT));
        let save = widget::button::suggested(tr("Save")).on_press_maybe(
            (!name.is_empty() && !saving).then_some(Message::Name(NameMessage::Save)),
        );
        let cancel = widget::button::standard(tr("Cancel"))
            .on_press_maybe((!saving).then_some(Message::Name(NameMessage::Cancel)));
        Some(
            widget::dialog()
                .title(tr("Rename this computer"))
                .control(
                    widget::column::with_capacity(2)
                        .spacing(theme::spacing().space_xxs)
                        .push(field)
                        .push(note),
                )
                .primary_action(crate::common::admin_only(save.into()))
                .secondary_action(cancel)
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::network_name;

    #[test]
    fn network_names() {
        for (typed, name) in [
            ("sterenn", "sterenn"),
            ("Portable de Léa", "Portable-de-Lea"),
            ("Léa's laptop", "Leas-laptop"),
            // (the other examples of the guide, devices.txt)
            ("Léas Laptop", "Leas-Laptop"),
            ("Portátil de Léa", "Portatil-de-Lea"),
            ("Portatile di Léa", "Portatile-di-Lea"),
            ("Notebook da Léa", "Notebook-da-Lea"),
            ("Léa’s laptop", "Leas-laptop"),
            ("Laptop Łucji", "Laptop-Lucji"),
            ("L’ordi de Zoé", "Lordi-de-Zoe"),
            ("  PC   du salon  ", "PC-du-salon"),
            ("Bureau.maison", "Bureau-maison"),
            ("Straße_1", "Strasse-1"),
            ("Œuvre & Cœur!", "OEuvre-Coeur"),
            ("João's PC", "Joaos-PC"),
            ("-pc-", "pc"),
            ("日本 PC", "PC"),
            ("日本", ""),
            ("!!!", ""),
            ("", ""),
        ] {
            assert_eq!(network_name(typed), name, "{typed}");
        }
        // 30 characters at most, after a word when one ends late enough,
        // never ending with a dash
        for (typed, name) in [
            (
                "Portable de Léa, bureau du deuxième étage",
                "Portable-de-Lea-bureau-du",
            ),
            (
                "Bureau de Jean-Baptiste au grenier",
                "Bureau-de-Jean-Baptiste-au",
            ),
            (
                "abcdefghijklmnopqrstuvwxyzabcd efg",
                "abcdefghijklmnopqrstuvwxyzabcd",
            ),
            (
                "PC abcdefghijklmnopqrstuvwxyzabcdefg",
                "PC-abcdefghijklmnopqrstuvwxyza",
            ),
        ] {
            assert_eq!(network_name(typed), name, "{typed}");
        }
        assert_eq!(network_name(&"é".repeat(100)).len(), 30);
        // The text that says so gives the same length
        assert!(
            super::TEXTS
                .iter()
                .any(|text| text.contains("30 characters"))
        );
        assert_eq!(super::MAX_LENGTH, 30);
    }

    /// What the helper accepts (sterenn-tools-helper hostname)
    #[test]
    fn network_names_are_hostnames() {
        for typed in ["Portable de Léa", "-x-", "a b c", "Ça va ?", "Ünïcödé 2"] {
            let name = network_name(typed);
            assert!(!name.starts_with('-') && !name.ends_with('-'), "{name}");
            assert!(name.len() <= super::MAX_LENGTH, "{name}");
            assert!(
                name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'),
                "{name}"
            );
            assert!(!name.contains("--"), "{name}");
        }
    }
}
