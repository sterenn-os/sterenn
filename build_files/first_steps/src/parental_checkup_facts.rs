// Parental controls: what the family check-up (parental_checkup.rs) reads
// on this computer, in the background.

use super::*;
use sterenn_apps::backup_status::{Backup, Family, last_backup};
use sterenn_apps::parental_code;

/// What is read in the background, as an account that is not root can
#[derive(Clone, Debug, Default)]
pub(super) struct Facts {
    /// The adults' accounts without a password (AccountsService)
    pub(super) no_password: BTreeSet<String>,
    /// The children whose web filter does not run
    pub(super) filter_down: BTreeSet<String>,
    /// The service that counts the screen time and applies the rules is
    /// stopped
    pub(super) service_down: bool,
    /// The time used cannot be written (a full disk)
    pub(super) time_unsaved: bool,
    /// The boot menu could not be locked (parental_boot.rs)
    pub(super) menu_open: bool,
    /// The parent's own backup (None: Déjà Dup is not installed)
    pub(super) backup: Option<Backup>,
    /// The family backup, once set up in Control Center
    pub(super) family: Option<Family>,
    /// Wrong parental codes today, when a parent should know: how many,
    /// when the last one was typed ("17:48"), in whose session
    pub(super) wrong_codes: Option<(usize, String, String)>,
}

#[cfg(test)]
impl Facts {
    /// All that can be wrong at once, for the layout's test
    pub(super) fn all_wrong(adult: &str, child: &str) -> Facts {
        Facts {
            no_password: BTreeSet::from([adult.to_owned()]),
            filter_down: BTreeSet::from([child.to_owned()]),
            service_down: false,
            time_unsaved: true,
            menu_open: true,
            backup: None,
            family: None,
            wrong_codes: Some((12, "17:48".to_owned(), child.to_owned())),
        }
    }
}

/// Reads the facts: `adults` for their password, `filtered` (the children
/// with a web filter) for their filter
pub(super) fn read_facts(adults: Vec<String>, filtered: Vec<String>) -> Task<Message> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                // What the service said at its last tick: nothing yet just
                // after it started
                let said = std::fs::read_to_string(parental_rules::ALIVE_PATH)
                    .ok()
                    .zip(Now::read())
                    .and_then(|(text, now)| parental_rules::alive(&text, now.unix))
                    .unwrap_or_default();
                Facts {
                    no_password: adults
                        .into_iter()
                        .filter(|user| password_mode(user) == Some(NO_PASSWORD))
                        .collect(),
                    filter_down: filtered
                        .into_iter()
                        .filter(|user| !said.filter_working || !filter_runs(user))
                        .collect(),
                    service_down: said.stuck
                        || output(
                            "systemctl",
                            &["is-active", "sterenn-parental-controls.service"],
                        )
                        .is_none(),
                    time_unsaved: !said.time_saved,
                    menu_open: !said.menu_locked,
                    backup: last_backup(),
                    family: Family::read(),
                    wrong_codes: wrong_codes(),
                }
            })
            .await
            .unwrap_or_default()
        },
        |facts| cosmic::Action::App(Message::Checkup(CheckupMessage::Facts(Box::new(facts)))),
    )
}

/// AccountsService's PasswordMode of an account without a password
const NO_PASSWORD: i32 = 2;

fn output(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program)
        .args(args)
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn password_mode(user: &str) -> Option<i32> {
    // o "/org/freedesktop/Accounts/User1000"
    let path = output(
        "busctl",
        &[
            "--system",
            "call",
            "org.freedesktop.Accounts",
            "/org/freedesktop/Accounts",
            "org.freedesktop.Accounts",
            "FindUserByName",
            "s",
            user,
        ],
    )?;
    let path = path.split('"').nth(1)?.to_owned();
    // i 0
    let mode = output(
        "busctl",
        &[
            "--system",
            "get-property",
            "org.freedesktop.Accounts",
            &path,
            "org.freedesktop.Accounts.User",
            "PasswordMode",
        ],
    )?;
    mode.strip_prefix("i ")?.parse().ok()
}

fn filter_runs(user: &str) -> bool {
    let Some(uid) = output("id", &["-u", user]) else {
        return false;
    };
    output(
        "systemctl",
        &["is-active", &format!("sterenn-family-dns@{uid}.service")],
    )
    .is_some()
}

/// The wrong codes typed today, from TOLD on (one wait at least), while a
/// code is chosen
fn wrong_codes() -> Option<(usize, String, String)> {
    if !parental_code::has_code() {
        return None;
    }
    let now = Now::read()?;
    let day_start = now.unix - i64::from(now.minute) * 60;
    let attempts = parental_code::load();
    let (count, last) = parental_code::wrong_since(&attempts, day_start)?;
    if count < parental_code::TOLD {
        return None;
    }
    let minute = i64::from(now.minute) + (last.at - now.unix).div_euclid(60);
    let time = parental_rules::clock(minute.rem_euclid(24 * 60) as u32);
    Some((count, time, last.user.clone()))
}
