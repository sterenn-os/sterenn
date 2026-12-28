// The live ISO's welcome tour: its welcome page (the language, the display,
// accessibility), the things to try in the trial session, and the page
// before the installer. Is this computer ready? is tour_view.rs's.

use super::*;
use crate::i18n::tr_n;

/// Control Center, on the page of a tool
const TOOLS_APPS: &[&str] = &[TOOLS, "--tool", "apps"];
const TOOLS_LOOK: &[&str] = &[TOOLS, "--tool", "look"];
const SHORTCUTS_SHEET: &[&str] = &[TOUR, "--shortcuts"];

/// The live welcome's illustration, smaller than HERO's 600 x 220 so that
/// the rows under it fit
const BANNER: (u16, u16) = (410, 150);

pub(super) const INSTALLERS: [&str; 2] = [
    "/usr/share/applications/liveinst.desktop",
    "/usr/share/applications/anaconda.desktop",
];

pub(super) const TEXTS: &[&str] = &[
    "Language and keyboard",
    "Keyboard: {}",
    "Change",
    "Games, GeForce NOW, office… in one click.",
    "WhatsApp, Netflix, Gmail in their own window.",
    "Theme, wallpaper, layout of the desktop.",
    "Super + F1 shows them all.",
    "Install an app",
    "Tiled windows",
    "This computer is ready",
    "Wi-Fi, sound, graphics, memory and disk checked.",
    "In your language",
    "The installer keeps the language and keyboard you chose.",
    "Once installed",
    "Automatic updates, parental controls, backups.",
];

/// A thing to try: its symbol, title, caption, button and what it does
struct Thing {
    symbol: &'static str,
    title: &'static str,
    caption: &'static str,
    label: &'static str,
    action: Action,
}

fn things() -> [Thing; 5] {
    [
        Thing {
            symbol: "software-store-symbolic",
            title: "Install an app",
            caption: "Games, GeForce NOW, office… in one click.",
            label: "Open",
            action: Action::Launch(TOOLS_APPS),
        },
        Thing {
            symbol: "web-browser-symbolic",
            title: "Web apps",
            caption: "WhatsApp, Netflix, Gmail in their own window.",
            label: "Try",
            action: Action::Launch(WEB_APPS),
        },
        Thing {
            symbol: "preferences-appearance-symbolic",
            title: "Make it yours",
            caption: "Theme, wallpaper, layout of the desktop.",
            label: "Try",
            action: Action::Launch(TOOLS_LOOK),
        },
        Thing {
            symbol: "preferences-window-management-symbolic",
            title: "Tiled windows",
            caption: "Super + Y puts them side by side.",
            label: "Turn on",
            action: Action::Try(Try::Tiling),
        },
        Thing {
            symbol: "preferences-desktop-keyboard-shortcuts-symbolic",
            title: "Keyboard shortcuts",
            caption: "Super + F1 shows them all.",
            label: "Show",
            action: Action::Launch(SHORTCUTS_SHEET),
        },
    ]
}

/// The texts of the things to try, for the translation check
pub(super) fn texts() -> Vec<&'static str> {
    let mut texts = TEXTS.to_vec();
    for thing in things() {
        texts.extend([thing.title, thing.caption, thing.label]);
    }
    texts
}

impl<T: Tour> App<T> {
    /// Display: Normal or Large, everything bigger at once
    /// (display_size.rs). On screens too small for it, the scale in
    /// Settings (the screen's symbol, as in Control Center). No choice
    /// until the screens are read
    pub(super) fn display_row<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        match self.display {
            Some(large) => settings::item_row(vec![
                row_disc("video-display-symbolic"),
                two_lines(
                    text::heading(tr("Display")).into(),
                    tr("The size of text, pointer and windows."),
                ),
                style::choice([tr("Normal"), tr("Large")], large, Message::Display),
            ]),
            None if !self.display_read => settings::item_row(vec![
                row_disc("video-display-symbolic"),
                two_lines(
                    text::heading(tr("Display")).into(),
                    tr("The size of text, pointer and windows."),
                ),
            ]),
            None => settings::item_row(vec![
                row_disc("video-display-symbolic"),
                two_lines(
                    text::heading(tr("Screen scale")).into(),
                    tr("Text and windows too small or too big?"),
                ),
                action_button(
                    "Settings",
                    "Settings",
                    &Action::Launch(&["cosmic-settings", "displays"]),
                ),
            ]),
        }
        .spacing(space_s)
        .into()
    }

    /// The live welcome's first page: the illustration, then the language
    /// and keyboard, the display and accessibility
    pub(super) fn live_welcome_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let illustration: Element<'a, Message> = match &self.welcome {
            Some(handle) => widget::svg(handle.clone())
                .width(BANNER.0)
                .height(BANNER.1)
                .into(),
            None => widget::icon::from_name("computer-symbolic").size(96).into(),
        };
        let mut said = live_locale::name_of(self.language.code).to_owned();
        if let Some(layout) = self.language.layout {
            said = format!("{said} · {}", fill(tr("Keyboard: {}"), tr(layout.name)));
        }
        let language = settings::item_row(vec![
            row_disc("preferences-desktop-locale-symbolic"),
            widget::column::with_capacity(2)
                .spacing(2)
                .push(text::heading(tr("Language and keyboard")))
                .push(dim_caption(said).wrapping(Wrapping::Word))
                .width(Length::Fill)
                .into(),
            widget::button::standard(tr("Change"))
                .on_press_maybe((!self.leaving).then_some(Message::ChangeLanguage))
                .into(),
        ])
        .spacing(space_s);
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(
                widget::container(illustration)
                    .padding([0, 0, space_s, 0])
                    .center_x(Length::Fill),
            )
            .push(
                settings::section()
                    .add(language)
                    .add(self.display_row(space_s))
                    .add(accessibility_row(space_s)),
            )
            .into()
    }

    /// The language screen in a window, then what the session has now
    /// (a new language restarts the session: the tour opens again then)
    pub(super) fn change_language(&mut self) -> Task<Message> {
        blocking(
            || {
                let screen = std::process::Command::new(TOUR)
                    .args(["--live-start", "--window"])
                    .status();
                if let Err(error) = screen {
                    eprintln!("Could not open the language screen: {error}");
                }
            },
            |()| Message::LanguageChanged,
        )
    }

    /// Things to try in the trial session, each with its button
    pub(super) fn live_try_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let rows = things()
            .into_iter()
            .map(|thing| {
                let label = match thing.action {
                    Action::Try(Try::Tiling) if self.tiling => "Turn off",
                    _ => thing.label,
                };
                settings::item_row(vec![
                    row_disc(thing.symbol),
                    two_lines(text::heading(tr(thing.title)).into(), tr(thing.caption)),
                    action_button(label, thing.title, &thing.action),
                ])
                .spacing(space_s)
                .into()
            })
            .collect();
        section(rows)
    }

    /// The last page: whether the computer is ready (the checks that are
    /// not all right, if any), what the installer keeps and what comes
    /// once installed, and the install guide
    pub(super) fn install_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let issues: Vec<&readiness::Check> = self
            .readiness
            .iter()
            .flatten()
            .filter(|check| check.status >= readiness::Status::Warn)
            .collect();
        let review = widget::button::standard(tr("Review")).on_press(Message::PageOpen(1));
        let ready = match (
            &self.readiness,
            issues.iter().map(|check| check.status).max(),
        ) {
            (None, _) => settings::item_row(vec![
                widget::progress_bar::indeterminate_circular()
                    .size(20.0)
                    .apply(widget::container)
                    .center_x(40)
                    .into(),
                text::body(tr("Checking this computer…"))
                    .width(Length::Fill)
                    .into(),
            ]),
            (Some(_), None) => settings::item_row(vec![
                status_icon(readiness::Status::Good),
                two_lines(
                    text::heading(tr("This computer is ready")).into(),
                    tr("Wi-Fi, sound, graphics, memory and disk checked."),
                ),
                review.into(),
            ]),
            (Some(_), Some(worst)) => {
                let title = if issues.len() == 1 {
                    tr("One thing to look at before installing").to_owned()
                } else {
                    fill(
                        tr_n(
                            "{} thing to look at before installing",
                            "{} things to look at before installing",
                            issues.len() as u64,
                        ),
                        &issues.len().to_string(),
                    )
                };
                let titles: Vec<&str> = issues.iter().map(|check| tr(check.title)).collect();
                settings::item_row(vec![
                    status_icon(worst),
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(title))
                        .push(dim_caption(titles.join(", ")).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                    review.into(),
                ])
            }
        }
        .spacing(space_s);
        let row = |symbol, title, caption| -> Element<'a, Message> {
            settings::item_row(vec![
                row_disc(symbol),
                two_lines(text::heading(tr(title)).into(), tr(caption)),
            ])
            .spacing(space_s)
            .into()
        };
        let guide = settings::item_row(vec![
            row_disc("help-browser-symbolic"),
            two_lines(
                text::heading(tr("Installation guide")).into(),
                tr("Keep Windows next to it, choose where to install, the NVIDIA key."),
            ),
            action_button(
                "Open",
                "Installation guide",
                &Action::OpenUri(install_url("")),
            ),
        ])
        .spacing(space_s);
        section(vec![
            ready.into(),
            row(
                "preferences-desktop-locale-symbolic",
                "In your language",
                "The installer keeps the language and keyboard you chose.",
            ),
            row(
                "software-update-available-symbolic",
                "Once installed",
                "Automatic updates, parental controls, backups.",
            ),
            guide.into(),
        ])
    }
}

/// The live session's installer
pub(super) fn installer() -> Option<&'static str> {
    INSTALLERS
        .into_iter()
        .find(|path| host::file(path).exists())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tour_pages::text_width::{catalogs, in_catalog, width};

    /// A caption and its button share the row: the most that showed on one
    /// line in every language (Spanish, the Display row: 479 px)
    const ROW_ROOM: f32 = 480.0;
    /// The guide button's outside-link mark
    const LINK_MARK: f32 = 20.0;
    /// Two keys drawn as keycaps (Super + Y), wider than their text
    const KEYCAPS: f32 = 24.0;

    /// Each caption of the live tour holds on one line beside its button,
    /// in every language: a second line would push the last row out of the
    /// window
    #[test]
    fn captions_hold_on_one_line() {
        let rows = things()
            .map(|thing| (thing.caption, Some(thing.label), 0.0))
            .into_iter()
            .chain([
                (
                    "Wi-Fi, sound, graphics, memory and disk checked.",
                    None,
                    0.0,
                ),
                (
                    "The installer keeps the language and keyboard you chose.",
                    None,
                    0.0,
                ),
                ("Automatic updates, parental controls, backups.", None, 0.0),
                (
                    "Keep Windows next to it, choose where to install, the NVIDIA key.",
                    Some("Open"),
                    LINK_MARK,
                ),
            ]);
        let rows: Vec<_> = rows.collect();
        let mut cut = Vec::new();
        for (lang, catalog) in &catalogs("po") {
            for (caption, label, mark) in &rows {
                let shown = in_catalog(catalog, caption);
                let keys = if shown.contains(" + ") { KEYCAPS } else { 0.0 };
                let button = label.map_or(0.0, |label| width(in_catalog(catalog, label), 14.0));
                if width(shown, style::CAPTION) + keys + button + mark > ROW_ROOM {
                    cut.push(format!("{lang}: {shown}"));
                }
            }
        }
        assert!(cut.is_empty(), "on two lines: {cut:#?}");
    }
}
