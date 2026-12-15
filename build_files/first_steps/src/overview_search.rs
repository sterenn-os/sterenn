// Control Center, the search in the header bar (overview.rs): through
// every tool, every setting inside the tools, every kind of apps and the
// pages of COSMIC Settings, in the words people use ("wifi", "printer",
// "slow"), in the window's language or in English, without minding accents.
// The best matches first, each as a row that opens it, in place of the
// page; Enter opens the one chosen, the arrows choose. Last, always: the
// same words in the guide.

use super::*;
use crate::Section;

pub const TEXTS: &[&str] = &[
    "What do you want to do?",
    "In {}",
    "In Settings",
    "Nothing in Control Center.",
    "Search “{}” in the guide",
    "Opens the Sterenn OS guide",
    "Enter",
    "Escape",
    "{} {} to choose, {} to open, {} to clear",
];

/// Every setting inside the tools that the search finds, besides the
/// tools themselves: its title, words that also find it (its caption), its
/// tool. Texts of the pages themselves, so they are already translated.
const SETTINGS: &[(&str, &str, Tool)] = &[
    ("Check now", "", Tool::Update),
    ("What’s new", "", Tool::Update),
    ("Automatic updates", "", Tool::Update),
    (
        "Device updates",
        "New versions of the BIOS, SSD, dock… from their makers.",
        Tool::Update,
    ),
    ("Get new features early", "", Tool::Advanced),
    ("An older version", "", Tool::Advanced),
    ("Another site", "WhatsApp, Netflix, Gmail…", Tool::WebApps),
    ("Disk space", "", Tool::Space),
    ("Trash", "", Tool::Space),
    (
        "Delete files that stayed in the trash for more than 30 days",
        "",
        Tool::Space,
    ),
    ("Warn when the disk is almost full", "", Tool::Space),
    ("Backups", "Déjà Dup", Tool::Backup),
    ("Printers and scanners", "", Tool::Print),
    ("OpenTabletDriver", "", Tool::Tablet),
    ("Battery charge limit", "", Tool::Battery),
    ("NVIDIA graphics card", "", Tool::Nvidia),
    (
        "Firmware settings (BIOS/UEFI)",
        "Restart into the computer’s own settings: boot order, virtualization, Secure Boot…",
        Tool::Advanced,
    ),
    (
        "Virtual machines",
        "virt-manager, to run Windows or another Linux in a window.",
        Tool::Advanced,
    ),
    (
        "FlatPark",
        "More apps in COSMIC Store, from outside Flathub. Less checked.",
        Tool::Advanced,
    ),
    ("Theme", "For every app and the desktop.", Tool::Look),
    (
        "Layout",
        "Panel and dock: like the Mac. One bar at the bottom: like Windows.",
        Tool::Look,
    ),
    ("Panel and dock always visible", "", Tool::Look),
    ("The Sterenn OS look", "", Tool::Repair),
    ("All desktop settings", "COSMIC", Tool::Repair),
    ("Apps that come with Sterenn OS", "", Tool::Repair),
    ("Read the guide", "", Tool::Help),
    ("Ask a question", "", Tool::Help),
    ("Report a problem", "", Tool::Help),
];

/// The words people use for each tool, besides its title and caption: a
/// list each language says in its own words
const TOOL_WORDS: &[(Tool, &str)] = &[
    (
        Tool::Update,
        "update, updates, upgrade, new version, system, security, virus, antivirus, firmware, BIOS",
    ),
    (
        Tool::Apps,
        "app, apps, application, program, software, install, uninstall, remove, store, Word, Excel, PowerPoint",
    ),
    (
        Tool::WebApps,
        "site, website, web page, shortcut, YouTube, Facebook, Instagram, Spotify, Outlook, Deezer, Disney+, Prime Video",
    ),
    (
        Tool::Space,
        "disk, space, storage, full, clean, clean up, delete, trash, slow, cache",
    ),
    (
        Tool::Backup,
        "backup, back up, save, copy, USB, external drive, NAS, cloud, Google Drive, OneDrive, photos, documents, restore, lost files",
    ),
    (Tool::Print, "printer, print, scanner, scan, ink"),
    (
        Tool::Tablet,
        "drawing tablet, graphics tablet, pen tablet, pen, stylus, drawing, Wacom, Huion, XP-Pen, Gaomon",
    ),
    (
        Tool::Phone,
        "phone, smartphone, mobile, Android, iPhone, photos, KDE Connect, notifications, SMS, LocalSend, cable",
    ),
    (
        Tool::Transfer,
        "new computer, old computer, move, migrate, export, import, LocalSend",
    ),
    (
        Tool::Inside,
        "processor, CPU, memory, RAM, model, about, system information, ASUS, ROG, fans, keyboard lighting, Armoury Crate",
    ),
    (
        Tool::Battery,
        "battery, charge, charging, laptop, plugged in",
    ),
    (
        Tool::Disks,
        "disk, drive, hard drive, partition, mount, USB, external drive",
    ),
    (
        Tool::Look,
        "theme, dark, light, layout, panel, dock, taskbar, wallpaper, background, colors, appearance, text size, bigger, larger, too small",
    ),
    (
        Tool::Picture,
        "picture, avatar, profile picture, user picture, login screen, lock screen, face, icon",
    ),
    (Tool::Nvidia, "graphics card, GPU, driver, games, NVIDIA"),
    (
        Tool::Fonts,
        "font, fonts, Arial, Times New Roman, Word, Windows, documents",
    ),
    (
        Tool::Parental,
        "child, children, kids, parental control, screen time, bedtime, family",
    ),
    (
        Tool::Rollback,
        "go back, previous version, undo, broken, problem after an update, restore, rollback",
    ),
    (
        Tool::Repair,
        "repair, fix, broken, reset, missing, problem, restore",
    ),
    (
        Tool::Help,
        "help, question, problem, bug, crash, slow, support, guide, documentation, manual",
    ),
    (
        Tool::RemoteHelp,
        "remote help, remote control, remote desktop, remote support, screen sharing, share my screen, relative, family, TeamViewer, AnyDesk, RustDesk",
    ),
    (
        Tool::Advanced,
        "terminal, command, ujust, developer, advanced, beta, BIOS, UEFI, virtual machine",
    ),
];

/// The words that find the computer's name, at the top of Your computer
const NAME_WORDS: &str = "name, computer name, rename, hostname, device name";

/// The same for each kind of apps of Install apps (apps.rs), by its title
const APPS_WORDS: &[(&str, &str)] = &[
    (
        "Office",
        "Word, Excel, PowerPoint, documents, spreadsheet, presentation, PDF, writing",
    ),
    (
        "Email, chat and video calls",
        "email, mail, chat, messages, video call, Zoom, Skype, Teams, WhatsApp",
    ),
    ("Browsers", "browser, web, navigator, Firefox, Chromium"),
    ("Passwords", "password, password manager, safe"),
    (
        "Graphics and photos",
        "photo, photos, pictures, drawing, image editing, Photoshop",
    ),
    (
        "Videos and streaming",
        "video, videos, music, editing, recording, streaming, VLC",
    ),
    (
        "Games",
        "games, gaming, play, controller, Minecraft, Fortnite",
    ),
    (
        "School and science",
        "school, homework, education, learning, math, science",
    ),
    ("Development", "programming, code, developer, IDE, Git"),
];

/// The pages of COSMIC Settings people look for here: its title, the words
/// that find it, its name for cosmic-settings
const COSMIC_PAGES: &[(&str, &str, &str)] = &[
    (
        "Wi-Fi",
        "wifi, wireless, internet, network, connection, hotspot",
        "wireless",
    ),
    (
        "Network",
        "network, internet, ethernet, cable, wired, connection, proxy",
        "network",
    ),
    ("VPN", "VPN, private network", "vpn"),
    (
        "Bluetooth",
        "bluetooth, headphones, earbuds, speaker, wireless",
        "bluetooth",
    ),
    (
        "Displays",
        "screen, display, monitor, resolution, brightness, night light, projector, second screen",
        "displays",
    ),
    (
        "Sound",
        "sound, volume, speakers, headphones, microphone, audio",
        "sound",
    ),
    (
        "Power and battery",
        "power, sleep, suspend, energy, battery, power saving",
        "power",
    ),
    (
        "Keyboard",
        "keyboard, layout, typing, keys, shortcuts",
        "keyboard",
    ),
    ("Mouse", "mouse, pointer, cursor, scrolling, speed", "mouse"),
    (
        "Touchpad",
        "touchpad, trackpad, tap, click, scrolling",
        "touchpad",
    ),
    (
        "Users",
        "user, users, account, password, login, sign in, picture",
        "users",
    ),
    (
        "Wallpaper",
        "wallpaper, background, picture, desktop",
        "wallpaper",
    ),
    (
        "Appearance",
        "appearance, accent color, colors, fonts, icons, window corners",
        "appearance",
    ),
    (
        "Date and time",
        "date, time, clock, hour, time zone",
        "date-time",
    ),
    (
        "Language and region",
        "language, region, formats, translation",
        "region-language",
    ),
    (
        "Accessibility",
        "accessibility, magnifier, zoom, contrast, screen reader, larger text",
        "accessibility",
    ),
    (
        "Notifications",
        "notifications, do not disturb, alerts",
        "notifications",
    ),
    (
        "Default apps",
        "default apps, browser, email, mail, open with, PDF",
        "default-apps",
    ),
];

/// The texts of the search to translate (sterenn-tools --check), besides
/// the pages' own
pub fn texts() -> Vec<&'static str> {
    let mut texts = TEXTS.to_vec();
    texts.extend(TOOL_WORDS.iter().map(|(_, words)| *words));
    texts.push(NAME_WORDS);
    texts.extend(APPS_WORDS.iter().map(|(_, words)| *words));
    for (title, words, _) in COSMIC_PAGES {
        texts.extend([*title, *words]);
    }
    texts
}

/// At most this many results, then the guide's row, so that the page does
/// not scroll in the 693 px window
const RESULTS: usize = 5;

/// What the search finds
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Found {
    Tool(Tool),
    /// A setting inside a tool: its title
    Setting(&'static str, Tool),
    /// The computer's name, at the top of Your computer: its Rename dialog
    Name,
    /// A kind of apps of Install apps: its index in apps::CATEGORIES
    Apps(usize),
    /// A page of COSMIC Settings: its title, its name for cosmic-settings
    Cosmic(&'static str, &'static str),
}

impl Found {
    /// Its symbol (a tool's own, or a plain one: false), its title and what
    /// it is; the same in the quick menu (quick.rs)
    pub(crate) fn texts(self) -> (&'static str, bool, &'static str, String) {
        match self {
            Found::Tool(tool) => {
                let (title, lead, _) = tool.texts();
                (tool.icon(), true, tr(title), tr(lead).to_owned())
            }
            Found::Setting(title, tool) => (
                tool.icon(),
                true,
                tr(title),
                fill(tr("In {}"), tr(tool.title())),
            ),
            Found::Name => (
                "tag-symbolic",
                false,
                tr("Rename this computer"),
                fill(tr("In {}"), tr(Section::Computer.title())),
            ),
            Found::Apps(n) => {
                let category = &crate::apps::CATEGORIES[n];
                (
                    category.icon,
                    true,
                    tr(category.title),
                    tr(category.caption).to_owned(),
                )
            }
            Found::Cosmic(title, _) => (
                "preferences-system-symbolic",
                false,
                tr(title),
                tr("In Settings").to_owned(),
            ),
        }
    }

    /// What opens it
    fn message(self) -> Message {
        match self {
            Found::Tool(tool) | Found::Setting(_, tool) => Message::Go(tool),
            Found::Name => Message::Rename,
            Found::Apps(n) => Message::Apps(n),
            Found::Cosmic(title, page) => Message::Settings(title, page),
        }
    }
}

/// Lower case, without accents, so that "theme" finds "Thème"
pub(crate) fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'ą' => 'a',
            'ç' | 'ć' => 'c',
            'è' | 'é' | 'ê' | 'ë' | 'ę' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ł' => 'l',
            'ñ' | 'ń' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ß' | 'ś' => 's',
            'ź' | 'ż' => 'z',
            c => c,
        })
        .collect()
}

/// The words of a text, folded: "Fond d’écran" is fond, d, ecran
fn words(text: &str) -> Vec<String> {
    fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// How well a word of the query matches one of `among`: 3 the same word,
/// or nearly (a plural, another ending: "ecran" and "ecrans",
/// "sauvegarder" and "sauvegarde"), 2 the start of one, 1 inside one (for
/// a word of four letters or more), 0 not at all
fn matches(word: &str, among: &[String]) -> u32 {
    let len = word.chars().count();
    let nearly = |other: &String| {
        let other_len = other.chars().count();
        (other.starts_with(word) && len >= 4 && other_len <= len + 2)
            || (word.starts_with(other.as_str()) && other_len >= 4 && len <= other_len + 2)
            || other == word
    };
    if among.iter().any(nearly) {
        3
    } else if among.iter().any(|other| other.starts_with(word)) {
        2
    } else if len >= 4 && among.iter().any(|other| other.contains(word)) {
        1
    } else {
        0
    }
}

/// A place the search can find: what it is, its title and its other
/// words, in English (translated by `translate` too)
struct Place {
    found: Found,
    title: &'static str,
    words: Vec<&'static str>,
    /// What a tool does, in the window's language only (in English too, its
    /// long sentences would find more than they should)
    lead: &'static str,
    /// Words not to translate (the names of apps)
    names: String,
}

/// Every place, in the order of the results that match as well: the tools,
/// the settings inside them, the computer's name, the kinds of apps, the
/// pages of COSMIC Settings.
/// Only the tools this account gets (`offered`) and their settings.
fn places(offered: &dyn Fn(Tool) -> bool) -> Vec<Place> {
    let tools = Tool::ALL
        .into_iter()
        .filter(|tool| offered(*tool))
        .map(|tool| {
            let (title, lead, usual) = tool.texts();
            let mut words = vec![usual];
            words.extend(
                TOOL_WORDS
                    .iter()
                    .filter(|(of, _)| *of == tool)
                    .map(|(_, words)| *words),
            );
            Place {
                found: Found::Tool(tool),
                title,
                words,
                lead,
                names: String::new(),
            }
        });
    let settings =
        SETTINGS
            .iter()
            .filter(|(_, _, tool)| offered(*tool))
            .map(|&(title, caption, tool)| Place {
                found: Found::Setting(title, tool),
                title,
                words: vec![caption],
                lead: "",
                names: String::new(),
            });
    let name = Place {
        found: Found::Name,
        title: "Rename this computer",
        words: vec![NAME_WORDS],
        lead: "",
        names: String::new(),
    };
    let apps = crate::apps::CATEGORIES
        .iter()
        .enumerate()
        .map(|(i, category)| {
            let mut words = vec![category.caption];
            words.extend(
                APPS_WORDS
                    .iter()
                    .filter(|(title, _)| *title == category.title)
                    .map(|(_, words)| *words),
            );
            Place {
                found: Found::Apps(i),
                title: category.title,
                words,
                lead: "",
                names: category
                    .tools()
                    .map(|tool| tool.name)
                    .collect::<Vec<_>>()
                    .join(" "),
            }
        });
    let cosmic = COSMIC_PAGES.iter().map(|&(title, words, page)| Place {
        found: Found::Cosmic(title, page),
        title,
        words: vec![words],
        lead: "",
        names: String::new(),
    });
    tools
        .chain(settings)
        .chain(std::iter::once(name))
        .chain(apps)
        .chain(cosmic)
        .collect()
}

/// The places whose words hold every word of the query, in the window's
/// language (`translate`) or in English, the best first: a word of the
/// title counts twice as much as another
pub(crate) fn search_in(
    query: &str,
    offered: &dyn Fn(Tool) -> bool,
    translate: &dyn Fn(&'static str) -> &'static str,
) -> Vec<Found> {
    let asked = words(query);
    if asked.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<(u32, Found)> = places(offered)
        .into_iter()
        .filter_map(|place| {
            let title = words(translate(place.title));
            let english_title = if translate(place.title) == place.title {
                Vec::new()
            } else {
                words(place.title)
            };
            // (in English too, when the window is in another language:
            // whole words or their starts, not "word" in "password")
            let mut others = words(&place.names);
            let mut english = Vec::new();
            for text in place.words.iter().filter(|text| !text.is_empty()) {
                others.extend(words(translate(text)));
                if translate(text) != *text {
                    english.extend(words(text));
                }
            }
            // (and what a tool does only as whole words of four letters or
            // more: its sentences hold many short ones, "son nom")
            let lead = words(translate(place.lead));
            let at_least = |least: u32, score: u32| if score >= least { score } else { 0 };
            let mut score = 0;
            for word in &asked {
                let best = [
                    2 * matches(word, &title),
                    2 * at_least(2, matches(word, &english_title)),
                    matches(word, &others),
                    at_least(2, matches(word, &english)),
                    if word.chars().count() >= 4 {
                        at_least(3, matches(word, &lead))
                    } else {
                        0
                    },
                ]
                .into_iter()
                .max()
                .unwrap_or(0);
                if best == 0 {
                    return None;
                }
                score += best;
            }
            Some((score, place.found))
        })
        .collect();
    // (the same score: in the order of places)
    found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    found
        .into_iter()
        .map(|(_, found)| found)
        .take(RESULTS)
        .collect()
}

/// What the search finds, in the window's language
pub(crate) fn search(query: &str) -> Vec<Found> {
    search_in(query, &crate::tools_account::offered, &tr)
}

/// A text for an address: letters, digits and -_.~ as they are, the rest
/// as %XX
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

/// The guide, its search open on these words (website/site.js)
pub(crate) fn guide_url(query: &str) -> String {
    crate::common::site_url(&format!("docs/?search={}", encoded(query.trim())))
}

impl Page {
    /// Whether the window shows the search's results, in place of the page
    /// (the arrows choose among them, tools.rs)
    pub fn is_searching(&self) -> bool {
        !self.query.trim().is_empty()
    }

    /// What is typed in the search
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The search emptied: a tool or a menu's entry was opened (tools.rs)
    pub fn clear_search(&mut self) {
        self.query.clear();
        self.selected = 0;
    }

    /// Up or down among the results, the guide's row last
    pub(super) fn step(&mut self, step: isize) {
        let rows = search(&self.query).len() + 1;
        self.selected = self.selected.saturating_add_signed(step).min(rows - 1);
    }

    /// What Enter opens: the row chosen
    pub(super) fn chosen(&self) -> Option<Message> {
        if !self.is_searching() {
            return None;
        }
        Some(search(&self.query).get(self.selected).map_or_else(
            || Message::Guide(self.query.trim().to_owned()),
            |found| found.message(),
        ))
    }

    /// The results: a row for each, the guide's last, then the keys
    pub fn results(&self) -> Element<'_, Message> {
        let space_xxs = theme::spacing().space_xxs;
        let query = self.query.trim();
        let found = search(query);
        let mut list = widget::column::with_capacity(found.len() + 2).spacing(space_xxs);
        // (nothing found: said, above the guide's row)
        if found.is_empty() {
            list = list.push(
                text::body(tr("Nothing in Control Center."))
                    .apply(widget::container)
                    .padding([space_xxs, theme::spacing().space_s]),
            );
        }
        for (i, place) in found.iter().enumerate() {
            let (icon, ours, title, caption) = place.texts();
            let icon = if ours {
                tool_icon(icon, 32)
            } else {
                plain_icon(icon)
            };
            list = list.push(result_row(
                icon,
                title.to_owned(),
                caption,
                i == self.selected,
                place.message(),
            ));
        }
        list = list.push(result_row(
            plain_icon("system-search-symbolic"),
            fill(tr("Search “{}” in the guide"), query),
            tr("Opens the Sterenn OS guide").to_owned(),
            self.selected >= found.len(),
            Message::Guide(query.to_owned()),
        ));
        widget::column::with_capacity(2)
            .spacing(theme::spacing().space_xs)
            .push(list)
            .push(keys_hint(
                tr("{} {} to choose, {} to open, {} to clear"),
                &["↑", "↓", tr("Enter"), tr("Escape")],
            ))
            .into()
    }
}

/// A result: its symbol, its title and what it is, as one button; the one
/// Enter opens with an accent border, the key and an arrow
fn result_row<'a>(
    icon: Element<'a, Message>,
    title: String,
    caption: String,
    chosen: bool,
    message: Message,
) -> Element<'a, Message> {
    let space_s = theme::spacing().space_s;
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let mut row = widget::row::with_capacity(4)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(icon)
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(row_title(title.clone()).ellipsize(one_line))
                .push(dim_caption(caption.clone()).ellipsize(one_line))
                .width(Length::Fill),
        );
    if chosen {
        row = row.push(crate::style::keycap(tr("Enter")));
    }
    row.push(crate::common::symbol("go-next-symbolic", 16))
        .padding([0, space_s])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(crate::style::tile_style(chosen))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(52.0))
        .name(title)
        .description(caption)
        .on_press(message)
        .into()
}

/// A round symbol without the accent color: what is not a tool of the
/// window (COSMIC Settings, the guide)
pub(crate) fn plain_icon<'a, M: 'a>(name: &'static str) -> Element<'a, M> {
    crate::common::symbol(name, 16)
        .apply(widget::container)
        .center(Length::Fixed(32.0))
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            let mut background = cosmic.on_bg_color();
            background.alpha = 0.1;
            cosmic::iced::widget::container::Style {
                icon_color: Some(cosmic.on_bg_color().into()),
                background: Some(cosmic::iced::Color::from(background).into()),
                border: cosmic::iced::Border {
                    radius: 16.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

/// "↑ ↓ to choose, Enter to open, Escape to clear", with keys: a sentence
/// and its keys, one for each {} (also the quick menu's)
pub(crate) fn keys_hint<'a, M: 'a>(
    sentence: &'static str,
    keys: &[&'static str],
) -> Element<'a, M> {
    let mut parts = sentence.split("{}");
    let mut row = widget::row::with_capacity(9)
        .spacing(4)
        .align_y(Alignment::Center);
    if let Some(before) = parts.next().filter(|before| !before.trim().is_empty()) {
        row = row.push(dim_caption(before.trim()));
    }
    for (key, after) in keys.iter().copied().zip(parts) {
        row = row.push(crate::style::keycap(key));
        if !after.trim().is_empty() {
            row = row.push(dim_caption(after.trim()));
        }
    }
    row.apply(widget::container)
        .padding([0, theme::spacing().space_xxs])
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn folds_accents() {
        assert_eq!(fold("Thème Sombre"), "theme sombre");
        assert_eq!(words("Fond d’écran"), ["fond", "d", "ecran"]);
        assert_eq!(
            fold("Tło pulpitu, źródła dźwięku"),
            "tlo pulpitu, zrodla dzwieku"
        );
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
        // Every word counts
        let battery = pages("battery limit");
        assert!(!battery.is_empty() && battery.iter().all(|page| page == "battery"));
        // Only what the account gets: neither Parental controls nor For
        // experienced users and its settings for a child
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
            ("fortnite", &["apps"]),
            ("rollback", &["rollback"]),
        ];
        assert_eq!(cases.len(), 68);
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
        for (code, query, expected) in [
            ("de", "drucker", "print"),
            ("de", "wlan", "settings:wireless"),
            ("de", "kindersicherung", "parental-controls"),
            ("es", "impresora", "print"),
            ("es", "pantalla", "settings:displays"),
            ("it", "stampante", "print"),
            ("it", "sfondo", "settings:wallpaper"),
            ("pt_BR", "impressora", "print"),
            ("pt_BR", "tela", "settings:displays"),
        ] {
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
}
