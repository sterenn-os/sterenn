// Control Center, Update, with "Show technical details" on
// (tools_details.rs), behind a "Technical details" button as in Get help:
// the exact version, with the image it comes from, to copy into a question
// or a report, and the update log, what the daily update (uupd.service),
// Check now (sterenn-update-check.service) and Download
// (uupd-manual.service) did, line by line. The system log is readable by
// administrators (journald gives the wheel group access): the button is
// theirs (tools_view.rs).

use super::*;
use cosmic::iced::core::text::Wrapping;

pub const TEXTS: &[&str] = &[
    "Technical details",
    "Exact version",
    "Update log",
    "What the last checks for updates did, line by line.",
    "Copy",
    "Copied.",
    "Nothing in the log yet, or only an administrator can read it.",
];

/// The version, with the F that Sterenn OS shows everywhere, and its image:
/// "F45.20261128.1, ghcr.io/sterenn-os/sterenn:stable"
fn exact(status: &Status) -> String {
    format!(
        "{}, {}",
        status.booted.shown_version(),
        status.booted.image()
    )
}

/// The last lines of uupd's log, in the background
fn read_log() -> Task<Message> {
    Task::perform(
        async {
            tokio::process::Command::new("journalctl")
                .args([
                    "--unit=uupd.service",
                    "--unit=uupd-manual.service",
                    "--unit=sterenn-update-check.service",
                    "--lines=40",
                    "--no-pager",
                    "--no-hostname",
                ])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .await
                .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
                .unwrap_or_default()
        },
        |log| cosmic::Action::App(Message::LogRead(log)),
    )
}

/// Whether journalctl gave lines of the log, rather than only its own
/// remarks ("-- No entries --", "-- Boot … --")
fn has_entries(log: &str) -> bool {
    log.lines()
        .any(|line| !line.trim().is_empty() && !line.starts_with("-- "))
}

impl Page {
    /// Show or hide the details (the log is read each time), the log
    /// read, the version copied
    pub(super) fn details_update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Log => {
                if self.log.take().is_none() {
                    return read_log();
                }
            }
            Message::LogRead(log) => self.log = Some(log),
            Message::CopyVersion => {
                if let Some(Ok(status)) = &self.status {
                    let exact = exact(status);
                    return Task::batch([
                        cosmic::iced::clipboard::write(exact),
                        self.toast("Copied."),
                    ]);
                }
            }
            _ => {}
        }
        Task::none()
    }

    /// The technical details, under Update's rows: the button, then once
    /// pressed the version and the log (None: the version is not read)
    pub fn details_view(&self) -> Option<Element<'_, Message>> {
        let Some(Ok(status)) = &self.status else {
            return None;
        };
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let copy = widget::button::icon(crate::common::symbol_handle("edit-copy-symbolic", 0))
            .name(tr("Copy"))
            .on_press(Message::CopyVersion);
        let copy = sterenn_apps::tip::above(copy, tr("Copy"));
        // Folded: open, they would make the page scroll in the window's
        // first size
        let button = widget::row::with_capacity(1)
            .push(
                widget::button::standard(tr("Technical details"))
                    .trailing_icon(crate::style::symbol_handle(
                        if self.log.is_some() {
                            "go-up-symbolic"
                        } else {
                            "go-down-symbolic"
                        },
                        0,
                    ))
                    .on_press(Message::Log),
            )
            .width(Length::Fill);
        let Some(log) = &self.log else {
            return Some(button.into());
        };
        let log = if has_entries(log) {
            text::monotext(log.trim())
                .size(12)
                .wrapping(Wrapping::WordOrGlyph)
        } else {
            text::body(tr(
                "Nothing in the log yet, or only an administrator can read it.",
            ))
            .wrapping(Wrapping::Word)
        };
        let section = settings::section()
            .add(
                settings::item_row(vec![
                    state_icon("dialog-information-symbolic", false),
                    two_lines(row_title(tr("Exact version")).into(), exact(status)),
                    copy,
                ])
                .spacing(space_s),
            )
            .add(
                settings::item_row(vec![
                    state_icon("utilities-terminal-symbolic", false),
                    two_lines(
                        row_title(tr("Update log")).into(),
                        tr("What the last checks for updates did, line by line.").to_owned(),
                    ),
                ])
                .spacing(space_s),
            )
            .add(widget::container(log.width(Length::Fill)).padding([space_xxs, space_s]));
        Some(
            widget::column::with_capacity(2)
                .spacing(space_s)
                .push(button)
                .push(section)
                .into(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_exact_version_has_the_f() {
        let mut status = Status::default();
        status.booted.version = "45.20261209-dev.ddd7b1a".to_owned();
        assert!(exact(&status).starts_with("F45.20261209-dev.ddd7b1a, "));
    }

    #[test]
    fn tells_a_log_from_journalctl_remarks() {
        assert!(!has_entries(""));
        assert!(!has_entries("-- No entries --\n"));
        assert!(has_entries(
            "-- Boot 3f2c… --\nNov 30 04:02:11 uupd[812]: System updated\n"
        ));
    }
}
