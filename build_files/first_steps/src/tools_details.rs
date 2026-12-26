// Control Center: "Show technical details" (Advanced), this
// account's choice: the command that does the same as a row, under it on
// hover (with_command), the version's number on Update's tile
// (overview.rs), the exact version and the update log on Update's page
// (updates_details.rs). Off by default, as most people never need them.
// Kept as an empty file in the account's settings folder.

use super::*;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

pub const TEXTS: &[&str] = &[
    "Show technical details",
    "Commands, exact versions and the update log.",
    "In a terminal:",
];

/// Whether the rows show their command: the pages read it as they read
/// the theme, rather than each keeping a copy of App::details
static COMMANDS: AtomicBool = AtomicBool::new(false);

/// After a moment: a row is a large target, the pointer crossing the page
/// does not light up every row it passes
const COMMAND_DELAY: std::time::Duration = std::time::Duration::from_millis(400);

fn file() -> PathBuf {
    system::config_dir().join("sterenn-tools/technical-details")
}

/// Whether this account shows them
pub fn shown() -> bool {
    file().exists()
}

/// Whether this window shows them: this account's choice, never on a
/// child's account (read once, when the window opens)
pub(super) fn load() -> bool {
    let on = shown() && !tools_account::child();
    COMMANDS.store(on, Ordering::Relaxed);
    on
}

/// A row and, with the technical details shown, the command that does
/// the same in a terminal, in a tooltip under the row while the pointer
/// is on it. Only a command that does what the row's control does: a row
/// without one shows nothing (docs/interface.md).
pub fn with_command<'a, M: 'a>(
    row: impl Into<Element<'a, M>>,
    command: impl Into<Option<&'static str>>,
) -> Element<'a, M> {
    let row = row.into();
    let Some(command) = command.into() else {
        return row;
    };
    if !COMMANDS.load(Ordering::Relaxed) {
        return row;
    }
    let tip = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(dim_caption(tr("In a terminal:")))
        .push(text::monotext(command).size(13));
    widget::tooltip(row, tip, widget::tooltip::Position::Bottom)
        .delay(COMMAND_DELAY)
        .into()
}

/// Shows them, or not, from now on for this account
pub fn set(on: bool) -> std::io::Result<()> {
    save(&file(), on)
}

/// Keeps a choice of this account: an empty file, there while it is on
pub(super) fn save(file: &Path, on: bool) -> std::io::Result<()> {
    if on {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(file, "")
    } else {
        match std::fs::remove_file(file) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }
}

impl App {
    /// The switch, first on Advanced's page, in the section
    /// of the update channel (updates_page.rs)
    pub(super) fn details_row(&self) -> Element<'_, Message> {
        let row = widget::settings::item_row(vec![
            common::state_icon("view-reveal-symbolic", false),
            common::label(
                tr("Show technical details"),
                tr("Commands, exact versions and the update log.").to_owned(),
            ),
            widget::toggler(self.details)
                .on_toggle(Message::Details)
                .into(),
        ])
        .spacing(theme::spacing().space_s);
        common::switch_row(
            row,
            tr("Show technical details"),
            Some(Message::Details(!self.details)),
        )
    }

    /// The switch was turned: saved for the next time, shown at once. Not
    /// saved: said in the dialog of what did not work, as in every tool.
    pub(super) fn set_details(&mut self, on: bool) {
        match set(on) {
            Ok(()) => {
                self.details = on;
                COMMANDS.store(on, Ordering::Relaxed);
            }
            Err(error) => self.cards.push(
                Failed::new(
                    tr("Show technical details"),
                    failure::local(&error.to_string()),
                    Message::Details(on),
                )
                .into(),
            ),
        }
    }
}
