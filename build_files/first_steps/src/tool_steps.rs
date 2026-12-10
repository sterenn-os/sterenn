// Control Center: "How it works", under the first row of the tools that
// have only one (Protect your files, Print and scan, Spare the battery,
// Microsoft fonts, NVIDIA driver, Drawing tablet, Go back): two or three steps, each a
// sentence and a line under it, so that the page tells more than its tile.
// A button a step names is written as the page shows it.

use crate::common::label;
use crate::i18n::tr;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, theme};

/// The steps of a tool: (what to do, a line under it)
pub type Steps = &'static [(&'static str, &'static str)];

pub const BACKUP: Steps = &[
    (
        "Plug in a USB drive",
        "An external drive or a large enough key. What it holds stays where it is.",
    ),
    (
        "Choose who is backed up",
        "The whole family at first: each account, and the Family folder.",
    ),
    (
        "That’s all",
        "The copy is made again by itself each time the drive is plugged in, even with no one logged in.",
    ),
];

pub const PRINT: Steps = &[
    (
        "Turn the printer on",
        "Plugged in by USB, or on the same Wi-Fi as this computer.",
    ),
    (
        "Print from any app",
        "It shows up by itself in the print window: most printers need no driver.",
    ),
    (
        "Not there?",
        "“Add or set up” adds it by hand, or changes its settings.",
    ),
];

pub const BATTERY: Steps = &[
    (
        "Leave it on when the laptop stays plugged in",
        "A battery kept full all day wears out sooner.",
    ),
    (
        "Turn it off before a trip",
        "The battery then charges fully. Turn it on again once back.",
    ),
    (
        "It stays as you leave it",
        "The change takes effect at once, and stays after a restart.",
    ),
];

pub const FONTS: Steps = &[
    (
        "Install them once",
        "They are downloaded from Microsoft’s own files, for your account.",
    ),
    (
        "Documents made on Windows look as they should",
        "In LibreOffice, the browser and every other app.",
    ),
    (
        "Restart the apps that were open",
        "They see the new fonts once started again.",
    ),
];

/// NVIDIA: the standard edition on a computer with an NVIDIA card
pub const NVIDIA_SWITCH: Steps = &[
    (
        "Click “Use it”",
        "Sterenn OS downloads its NVIDIA edition in the background. Your files and apps stay as they are.",
    ),
    (
        "Restart when it is ready",
        "The computer then starts with NVIDIA’s own driver.",
    ),
    (
        "Allow the driver once, if asked",
        "With Secure Boot on, this page then shows how, step by step.",
    ),
];

/// NVIDIA: the driver waits for its key (Secure Boot). The blue screen's
/// words are in English on every computer (MokManager).
pub const NVIDIA_KEY: Steps = &[
    (
        "Click “Allow”, then restart",
        "Your password is asked first.",
    ),
    (
        "On the blue screen, choose Enroll MOK",
        "Then Continue and Yes. The keyboard may be in QWERTY.",
    ),
    (
        "Type sterennos, then choose Reboot",
        "The driver loads from then on. This is asked only once.",
    ),
];

/// NVIDIA: the NVIDIA edition, its driver in use
pub const NVIDIA_IN_USE: Steps = &[
    (
        "Nothing to install",
        "NVIDIA’s driver is part of Sterenn OS: it comes with each new version.",
    ),
    (
        "Something wrong after an update?",
        "“Go back” returns to the previous version, driver included.",
    ),
];

/// Drawing tablet: Linux's own driver first, OpenTabletDriver when needed
pub const TABLET: Steps = &[
    (
        "Plug it in and draw",
        "The pen moves the pointer, and pressing harder draws a thicker line in Krita or GIMP.",
    ),
    (
        "Several screens?",
        "“Settings” chooses the screen the pen covers, under Input devices.",
    ),
    (
        "Buttons to set, or a tablet Linux does not know?",
        "Install OpenTabletDriver. It works in every account, and replaces Linux’s own driver until you remove it.",
    ),
];

/// Drawing tablet with OpenTabletDriver
pub const TABLET_DRIVER: Steps = &[
    (
        "Open OpenTabletDriver",
        "Choose the part of the tablet you draw on, the screen it covers, and what each button does.",
    ),
    ("Click “Save”", "Each account keeps its own settings."),
    (
        "Back to Linux’s own driver?",
        "Remove OpenTabletDriver: Linux’s own driver takes the tablet again.",
    ),
];

pub const ROLLBACK: Steps = &[
    (
        "Click “Go back to it”",
        "The previous version is set to start at the next restart.",
    ),
    (
        "Restart",
        "The computer starts as it was before the last update.",
    ),
    (
        "Updates start again with the next version",
        "The one you left will not be installed again.",
    ),
];

/// Every text, for the translation check (sterenn-tools --check)
pub fn texts() -> Vec<&'static str> {
    let mut texts = vec!["How it works"];
    for steps in [
        BACKUP,
        PRINT,
        BATTERY,
        FONTS,
        NVIDIA_SWITCH,
        NVIDIA_KEY,
        NVIDIA_IN_USE,
        TABLET,
        TABLET_DRIVER,
        ROLLBACK,
    ] {
        for (step, line) in steps {
            texts.extend([*step, *line]);
        }
    }
    texts
}

/// "How it works": a heading, then the steps, numbered
pub fn view<'a, M: Clone + 'static>(steps: Steps) -> Element<'a, M> {
    view_under("How it works", steps)
}

/// The same under another heading (what comes next, once a tool is at
/// work)
pub fn view_under<'a, M: Clone + 'static>(heading: &'static str, steps: Steps) -> Element<'a, M> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let section =
        steps
            .iter()
            .enumerate()
            .fold(settings::section(), |section, (i, (step, line))| {
                section.add(
                    settings::item_row(vec![number(i + 1), label(tr(step), tr(line).to_owned())])
                        .spacing(space_s),
                )
            });
    widget::column::with_capacity(2)
        .spacing(space_xxs)
        .push(
            text::heading(tr(heading))
                .apply(widget::container)
                .padding([space_xxs, 0, 0, 0]),
        )
        .push(section)
        .width(Length::Fill)
        .into()
}

/// A step's number, in a small round shape
pub fn number<'a, M: 'static>(n: usize) -> Element<'a, M> {
    text::body(n.to_string())
        .font(cosmic::font::bold())
        .align_x(Alignment::Center)
        .apply(widget::container)
        .center(Length::Fixed(24.0))
        .class(theme::Container::custom(|theme| {
            let mut background = theme.cosmic().on_bg_color();
            background.alpha = 0.1;
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(background).into()),
                border: cosmic::iced::Border {
                    radius: 12.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

use cosmic::cosmic_theme;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_has_two_or_three_steps() {
        for steps in [
            BACKUP,
            PRINT,
            BATTERY,
            FONTS,
            NVIDIA_SWITCH,
            NVIDIA_KEY,
            NVIDIA_IN_USE,
            TABLET,
            TABLET_DRIVER,
            ROLLBACK,
        ] {
            assert!((2..=3).contains(&steps.len()));
        }
    }
}
