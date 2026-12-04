// Sterenn OS Tools: "Show technical details" (For experienced users), this
// account's choice: the ujust command under each tool (tools_view.rs), the
// version's number on Update's tile (overview.rs), the exact version and
// the update log on Update's page (updates_details.rs). Off by default, as
// most people never need them; kept as an empty file in the account's
// settings folder.

use super::*;
use std::path::PathBuf;

pub const TEXTS: &[&str] = &[
    "Show technical details",
    "The ujust commands, the exact versions and the update log.",
];

fn file() -> PathBuf {
    system::config_dir().join("sterenn-tools/technical-details")
}

/// Whether this account shows them
pub fn shown() -> bool {
    file().exists()
}

/// Shows them, or not, from now on for this account
pub fn set(on: bool) -> std::io::Result<()> {
    let file = file();
    if on {
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&file, "")
    } else {
        match std::fs::remove_file(&file) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    }
}

impl App {
    /// The switch, first on For experienced users' page, in the section
    /// of the update channel (updates_page.rs)
    pub(super) fn details_row(&self) -> Element<'_, Message> {
        let row = widget::settings::item_row(vec![
            common::state_icon("view-reveal-symbolic", false),
            common::label(
                tr("Show technical details"),
                tr("The ujust commands, the exact versions and the update log.").to_owned(),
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
            Ok(()) => self.details = on,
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
