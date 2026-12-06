// The computer's name, first row of What's inside (more.rs): the name other
// devices see on the network and in Bluetooth, in a box drawn as a field,
// and Rename, which makes the box a field. People type the name they want
// ("Léa's laptop"); a computer's name on the network only holds letters
// without accents, digits and dashes, so what will be saved ("Leas-laptop")
// shows under the field before Save. Save asks for the administrator
// password once (pkexec, sterenn-tools-helper hostname), which sets the name
// as COSMIC Settings' "Device name" does (the static hostname, through
// systemd-hostnamed, which also renames the running system): both always
// show the same name.

use super::{Message, Page, refresh};
use crate::common::{fill, state_icon};
use crate::failure::{Failed, Outcome};
use crate::i18n::tr;
use cosmic::Apply;
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, LineHeight, Wrapping};
use cosmic::iced::{Alignment, Background, Border, Color, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, theme};

/// The longest name, well under the 63 characters of a hostname: it shows
/// whole in its box and in the lists of other devices
const MAX_LENGTH: usize = 30;

/// The width of the name's box and of the field
const FIELD_WIDTH: f32 = 260.0;

pub const TEXTS: &[&str] = &[
    "Name",
    "Seen by other devices on the network and in Bluetooth.",
    "Rename",
    "Type its new name.",
    "It will be called {}.",
    "It will be called {}: no spaces or accents, for the network.",
    "It will be called {}: no spaces or accents, 30 characters at most.",
    "Use at least one letter or digit.",
];

#[derive(Clone, Debug)]
pub enum NameMessage {
    /// Rename: the field opens, empty, the name as its placeholder
    Open,
    Input(String),
    Cancel,
    Save,
    Done(Outcome),
}

/// The field, while it is open, and whether Save runs
#[derive(Default)]
pub struct NameView {
    typed: Option<String>,
    saving: bool,
}

impl NameView {
    /// The field open with a name typed (the image's screenshot test)
    pub fn preview(typed: &str) -> Self {
        NameView {
            typed: Some(typed.to_owned()),
            saving: false,
        }
    }

    /// Whether the field is open (Rename pressed)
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
/// languages written with the Latin alphabet; None for anything else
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
                let current = self.state.as_ref().map(|state| state.name.as_str());
                if name.is_empty() || self.name.saving {
                    return Task::none();
                }
                if current == Some(name.as_str()) {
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
                    // The password prompt dismissed: the field stays as it was
                    None => return Task::none(),
                    Some(Err(failure)) => {
                        self.failed = Some(Failed::new(
                            tr("Name"),
                            failure,
                            Message::Name(NameMessage::Save),
                        ));
                    }
                    Some(Ok(())) => self.name.typed = None,
                }
                return refresh();
            }
        }
        Task::none()
    }

    /// The title, the name in a box under it, a line under the box and the
    /// buttons. Before Rename the box only shows the name; Rename makes it
    /// the field, what will be saved under it, Cancel and Save. Both have
    /// the same height: nothing moves when Rename is pressed.
    pub(super) fn name_row<'a>(&'a self, current: &'a str) -> Element<'a, Message> {
        let space_xxs = theme::spacing().space_xxs;
        let Some(typed) = &self.name.typed else {
            let rename = widget::button::standard(tr("Rename"))
                .on_press(Message::Name(NameMessage::Open))
                .into();
            return name_layout(
                name_box(current),
                tr("Seen by other devices on the network and in Bluetooth.").to_owned(),
                rename,
            );
        };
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
        let mut field = crate::style::text_field(current, typed)
            .id(field_id())
            .width(Length::Fixed(FIELD_WIDTH));
        if !self.name.saving {
            field = field
                .on_input(|typed| Message::Name(NameMessage::Input(typed)))
                .on_submit(|_| Message::Name(NameMessage::Save));
        }
        let buttons: Element<'a, Message> = if self.name.saving {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(20.0))
                .push(text::body(tr("Working…")))
                .into()
        } else {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .push(
                    widget::button::standard(tr("Cancel"))
                        .on_press(Message::Name(NameMessage::Cancel)),
                )
                .push(crate::common::admin_only(
                    widget::button::suggested(tr("Save"))
                        .on_press_maybe(
                            (!name.is_empty()).then_some(Message::Name(NameMessage::Save)),
                        )
                        .into(),
                ))
                .into()
        };
        name_layout(field.into(), note, buttons)
    }
}

/// The row: its symbol, then the title, the box and the line under it, then
/// the buttons
fn name_layout<'a>(
    field: Element<'a, Message>,
    note: String,
    buttons: Element<'a, Message>,
) -> Element<'a, Message> {
    let spacing = theme::spacing();
    settings::item_row(vec![
        state_icon("tag-symbolic", false),
        widget::column::with_capacity(3)
            .spacing(spacing.space_xxs)
            .push(crate::style::row_title(tr("Name")))
            .push(field)
            .push(crate::style::dim_caption(note).wrapping(Wrapping::Word))
            .width(Length::Fill)
            .into(),
        buttons,
    ])
    .spacing(spacing.space_s)
    .into()
}

/// The name in a box drawn as the field is (libcosmic's text input: its
/// padding, text size, background and border), with nothing to type in: a
/// text input without on_input would be dimmed, with a "not allowed" pointer
fn name_box(name: &str) -> Element<'_, Message> {
    widget::text(name)
        .size(14.0)
        .line_height(LineHeight::default())
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
        .apply(widget::container)
        .padding(theme::spacing().space_xxs)
        .width(Length::Fixed(FIELD_WIDTH))
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            let container = theme.current_container();
            let mut background: Color = container.small_widget.into();
            background.a = 0.25;
            widget::container::Style {
                background: Some(Background::Color(background)),
                border: Border {
                    radius: cosmic.corner_radii.radius_s.into(),
                    width: 2.0,
                    color: container.component.divider.into(),
                },
                ..Default::default()
            }
        }))
        .into()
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
