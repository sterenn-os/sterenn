// Update: the first row when no new version waits. It says whether updates
// go through (updates_checked.rs): up to date, not checked yet, failing, or
// turned off, with the button that turns them back on. The toolbox warns
// with the same words (tools_status.rs).

use super::*;
use crate::updates_checked::{Checked, Health};

pub const TEXTS: &[&str] = &[
    "Not checked yet",
    "It looks for an update every day, once online.",
    "Updates are not going through",
    "No check has gone through since {}.",
    "No check has gone through yet.",
    "Automatic updates are turned off",
    "Security fixes no longer arrive by themselves.",
    "Turn them back on",
    "Update problem",
    "The last check that went through was {} days ago.",
];

impl Page {
    pub(super) fn health_row<'a>(
        &'a self,
        status: &'a Status,
        channel_text: &str,
        check: Element<'a, Message>,
        space_s: u16,
    ) -> Element<'a, Message> {
        let mut caption = format!("{}.", crate::when::version(&status.booted.version));
        if status.booted.channel() != Some(Channel::Stable) {
            caption = format!("{caption} {channel_text}.");
        }
        let (standing, title, said) = match &status.health {
            Health::Checked(checked) => (
                Standing::Good,
                tr("Your computer is up to date"),
                checked_text(checked),
            ),
            Health::NotYet => (
                Standing::Plain("document-open-recent-symbolic"),
                tr("Not checked yet"),
                Some(tr("It looks for an update every day, once online.").to_owned()),
            ),
            Health::Failing(since) => (
                Standing::Warns,
                tr("Updates are not going through"),
                Some(failing_text(since.as_ref())),
            ),
            Health::Off => (
                Standing::Warns,
                tr("Automatic updates are turned off"),
                Some(tr("Security fixes no longer arrive by themselves.").to_owned()),
            ),
        };
        if let Some(said) = said {
            caption = format!("{caption} {said}");
        }
        let button = if status.health != Health::Off {
            check
        } else if self.busy == Some(Busy::TurningOn) {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            crate::common::admin_only(
                widget::button::suggested(tr("Turn them back on"))
                    .on_press_maybe(self.busy.is_none().then_some(Message::AutomaticOn))
                    .into(),
            )
        };
        settings::item_row(vec![
            standing_icon(standing),
            two_lines(row_title(title).into(), caption),
            button,
        ])
        .spacing(space_s)
        .into()
    }
}

/// "No check has gone through since November 21."
fn failing_text(since: Option<&Checked>) -> String {
    since
        .and_then(|since| crate::when::day(since.month, since.day))
        .map_or_else(
            || tr("No check has gone through yet.").to_owned(),
            |day| fill(tr("No check has gone through since {}."), &day),
        )
}

/// The toolbox's alert when updates do not go through (None: they do),
/// with how urgent it is (tools_status.rs)
pub fn alert(health: &Health) -> Option<(&'static str, String)> {
    match health {
        Health::Off => Some((
            tr("Automatic updates are turned off"),
            tr("Security fixes no longer arrive by themselves.").to_owned(),
        )),
        Health::Failing(since) => Some((
            tr("Updates are not going through"),
            match since {
                Some(since) => fill(
                    tr("The last check that went through was {} days ago."),
                    &since.days_ago.to_string(),
                ),
                None => tr("No check has gone through yet.").to_owned(),
            },
        )),
        Health::Checked(_) | Health::NotYet => None,
    }
}
