// Sterenn OS Tools, Update: Check now only looks for a new version
// (sterenn-update-check.service); the version found shows with a Download
// button, which starts the update the daily timer runs (uupd-manual.service).
// The check skips a version left with "Go back", as the automatic update
// does (sterenn-bootc).

use super::*;

pub const TEXTS: &[&str] = &[
    "A new version is available",
    "Download it now, or let the automatic update do it. It starts at the next restart.",
    "Download",
    "You are up to date. The version of {} stays set aside.",
    "You are up to date. Version {} stays set aside.",
];

/// Looks for a new version, without downloading it. Any account may start
/// it, without a password (20-sterenn-update-check.rules).
pub(super) async fn check() -> Outcome {
    run_unit("sterenn-update-check.service").await
}

/// The same update as the daily timer: the new version, downloaded for the
/// next restart, then the apps. Allowed without a password by uupd's own
/// polkit rule.
pub(super) async fn download() -> Outcome {
    run_unit("uupd-manual.service").await
}

/// Starts a service and waits for its end. systemctl only says that it
/// failed: the details are the end of its log (readable by administrators).
async fn run_unit(unit: &str) -> Outcome {
    let outcome = failure::run("systemctl", vec!["start".to_owned(), unit.to_owned()], None).await;
    let Some(Err(error)) = outcome else {
        return outcome;
    };
    let log = tokio::process::Command::new("journalctl")
        .args([
            &format!("--unit={unit}"),
            "--lines=40",
            "--no-pager",
            "--output=cat",
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .await
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    Some(Err(failure::failure(&format!("{log}\n{}", error.details))))
}

/// After a check that found nothing new: up to date, and the version left
/// with "Go back" still set aside when there is one
pub(super) fn up_to_date(status: &Status) -> String {
    let held = status
        .held
        .as_deref()
        .filter(|held| *held != status.booted.version);
    let Some(held) = held else {
        return tr("You are up to date.").to_owned();
    };
    match crate::when::version_named(held) {
        Some(named) => fill(
            tr("You are up to date. The version of {} stays set aside."),
            &named,
        ),
        None => fill(
            tr("You are up to date. Version {} stays set aside."),
            &shown_version(held),
        ),
    }
}

impl Page {
    /// The version found and its Download button, until it is on the disk
    pub(super) fn found_row<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Element<'a, Message>> {
        let found = status.new_version()?;
        let mut row = vec![
            state_icon("software-update-available-symbolic", true),
            two_lines(
                row_title(tr("A new version is available")).into(),
                format!(
                    "{}. {}",
                    crate::when::version_full(&found.version),
                    tr(
                        "Download it now, or let the automatic update do it. It starts at the next restart."
                    )
                ),
            ),
        ];
        // Downloading: the progress row under it says how far
        if self.progress.is_none() {
            row.push(if self.busy == Some(Busy::Downloading) {
                widget::progress_bar::indeterminate_circular().into()
            } else {
                // The main action, unless a version already waits for its
                // Restart
                let download = if status.staged.is_none() {
                    widget::button::suggested(tr("Download"))
                } else {
                    widget::button::standard(tr("Download"))
                };
                download
                    .on_press_maybe(self.busy.is_none().then_some(Message::Download))
                    .into()
            });
        }
        Some(settings::item_row(row).spacing(space_s).into())
    }
}
