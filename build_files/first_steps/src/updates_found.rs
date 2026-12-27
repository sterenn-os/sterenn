// Control Center, Update: Check now only looks for a new version
// (sterenn-update-check.service). The version found shows with a Download
// button, which starts the update the daily timer runs (uupd-manual.service).
// The check skips a version left with "Go back", as the automatic update
// does (sterenn-bootc).

use super::*;

/// The last error line of a check or download (sterenn-bootc), readable by
/// every account: a standard account cannot read the journal
const ERROR: &str = "/run/sterenn/update-error";

pub const TEXTS: &[&str] = &[
    GENUINE,
    "A new version is available",
    "An earlier version is available",
    "It also arrives by itself.",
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

const GENUINE: &str = "The update could not be verified. Nothing was installed.";

/// Starts a service and waits for its end. systemctl only says that it
/// failed: the details are the end of its log (readable by administrators),
/// else the error line sterenn-bootc noted.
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
    let log = if log.trim().is_empty() {
        std::fs::read_to_string(sterenn_apps::host::file(ERROR)).unwrap_or_default()
    } else {
        log
    };
    Some(Err(told(&format!("{log}\n{}", error.details))))
}

/// The words of an image that is not installed: not signed as ours
/// (containers' signature policy, as skopeo reports it to bootc), or not a
/// version the channel can serve (sterenn-bootc)
const REFUSED: &[&str] = &[
    "a signature was required",
    "none of the signatures were accepted",
    "signature verification failed",
    "signature for identity",
    "signature for digest",
    "rejected by policy",
    "version refused",
];

/// The failure, with an image refused told as such: no bug to report
fn told(error: &str) -> Failure {
    let mut told = failure::failure(error);
    let error = error.to_lowercase();
    if REFUSED.iter().any(|words| error.contains(words)) {
        told.cause = failure::Cause::Known(tr(GENUINE).to_owned());
    }
    told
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

/// The version found, beside the one running: an earlier one when the last
/// was recalled, or on another channel
fn available(found: &str, running: &str) -> &'static str {
    tr(if is_before(found, running) {
        "An earlier version is available"
    } else {
        "A new version is available"
    })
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
            // (when it starts is said once it is downloaded)
            status_text(
                available(&found.version, &status.booted.version).to_owned(),
                format!(
                    "{}. {}",
                    crate::when::version_beside(&found.version, &status.booted.version),
                    // (turned off, nothing downloads it by itself)
                    if status.health.off() {
                        tr("It starts at the next restart.")
                    } else {
                        tr("It also arrives by itself.")
                    }
                ),
            ),
        ];
        // Downloading: the progress row takes its place once bootc says how
        // far
        let mut command = None;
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
                command = Job::Download.terminal();
                download
                    .on_press_maybe(self.busy.is_none().then_some(Message::Download))
                    .into()
            });
        }
        Some(crate::tools_details::with_command(
            settings::item_row(row).spacing(space_s),
            command,
        ))
    }
}

impl Page {
    /// Update's row on The essentials (tools_menu.rs): the page's main
    /// action. Restart when a version waits for it, Download when one was
    /// found, else Check now (not on a version of its own, which does not
    /// update). None while a change runs: the row says it.
    pub fn row_control(&self, suggested: bool) -> Option<Element<'_, Message>> {
        let button = |label| {
            if suggested {
                widget::button::suggested(tr(label))
            } else {
                widget::button::standard(tr(label))
            }
        };
        let status = self.status.as_ref()?.as_ref().ok()?;
        if self.busy.is_some() || self.progress.is_some() || status.rollback_queued {
            return None;
        }
        let button = if status.staged.is_some() {
            button("Restart").on_press(Message::Restart)
        } else if status.new_version().is_some() {
            button("Download").on_press(Message::Download)
        } else if matches!(
            status.booted.channel(),
            Some(Channel::Stable | Channel::Testing | Channel::Dev)
        ) {
            widget::button::standard(tr("Check now")).on_press(Message::CheckNow)
        } else {
            return None;
        };
        Some(button.into())
    }

    /// The command of row_control's button, on hover (Restart has none)
    pub fn row_command(&self) -> Option<&'static str> {
        let status = self.status.as_ref()?.as_ref().ok()?;
        if self.busy.is_some() || self.progress.is_some() || status.rollback_queued {
            return None;
        }
        if status.staged.is_some() {
            None
        } else if status.new_version().is_some() {
            Job::Download.terminal()
        } else if matches!(
            status.booted.channel(),
            Some(Channel::Stable | Channel::Testing | Channel::Dev)
        ) {
            Job::Check.terminal()
        } else {
            None
        }
    }

    /// What Update's row says while the check or the download runs, and
    /// how far the download is (None: neither runs)
    pub fn working(&self) -> Option<String> {
        if let Some(progress) = &self.progress {
            return Some(progress.text());
        }
        match self.busy? {
            Busy::Checking => Some(tr("Checking…").to_owned()),
            Busy::Downloading => {
                Some(tr("Downloading the new version… This can take a few minutes.").to_owned())
            }
            _ => None,
        }
    }

    /// What Update's row says of a version found and not downloaded yet
    /// (None: none, or one already waits for its restart)
    pub fn found(&self) -> Option<&'static str> {
        let status = self.status.as_ref()?.as_ref().ok()?;
        let found = status.new_version().filter(|_| status.staged.is_none())?;
        Some(available(&found.version, &status.booted.version))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_stays_set_aside() {
        let mut status = Status::default();
        status.booted.version = "45.20261127".to_owned();
        assert_eq!(up_to_date(&status), "You are up to date.");
        status.held = Some("45.20261128".to_owned());
        assert_eq!(
            up_to_date(&status),
            "You are up to date. The version of November 28 (F45.20261128) stays set aside."
        );
        // Back on it: nothing is set aside
        status.held = Some("45.20261127".to_owned());
        assert_eq!(up_to_date(&status), "You are up to date.");
    }

    #[test]
    fn an_image_refused_is_no_bug() {
        for reason in [
            "A signature was required, but no signature exists",
            "cryptographic signature verification failed: invalid signature when validating ASN.1",
            "Signature for digest sha256:1a2b does not match",
            "Running image docker://ghcr.io/sterenn-os/sterenn:stable is rejected by policy.",
        ] {
            let error =
                format!("error: Creating importer: failed to invoke method OpenImage: {reason}");
            let refused = told(&error);
            assert_eq!(refused.cause, failure::Cause::Known(GENUINE.to_owned()));
            assert!(refused.details.contains(reason));
        }
        let old = "error: Version refused: 45.20261101 is more than 30 days older than 45.20261220";
        assert_eq!(told(old).cause, failure::Cause::Known(GENUINE.to_owned()));
        assert_eq!(
            told("error: Fetching manifest: 503 Service Unavailable").cause,
            failure::Cause::Server
        );
    }
}
