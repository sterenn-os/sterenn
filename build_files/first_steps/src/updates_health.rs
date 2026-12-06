// Update: the first row when no new version waits. It says whether updates
// go through (updates_checked.rs): up to date, not checked yet, failing,
// turned off, with the button that turns them back on, or a version that no
// longer gets fixes. The toolbox warns with the same words (tools_status.rs).

use super::*;
use crate::updates_checked::{Checked, Ended, Health};

pub const TEXTS: &[&str] = &[
    "Not checked yet",
    "The computer looks for an update every day, once online.",
    "Updates are not going through",
    "No check has gone through since {}.",
    "No check has gone through yet.",
    "Automatic updates are turned off",
    "Security fixes no longer arrive by themselves.",
    "Turn them back on",
    "Update problem",
    "The last check that went through was {} days ago.",
    "This version no longer gets security fixes",
    "Support for this version ended on {}.",
    "No newer version has reached this computer for {} weeks.",
];

impl Page {
    pub(super) fn health_row<'a>(
        &'a self,
        status: &'a Status,
        channel_text: &str,
        check: Element<'a, Message>,
        space_s: u16,
    ) -> Element<'a, Message> {
        let mut caption = format!("{}.", crate::when::version_full(&status.booted.version));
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
                Some(tr("The computer looks for an update every day, once online.").to_owned()),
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
            Health::Ended(ended) => (
                Standing::Warns,
                tr("This version no longer gets security fixes"),
                Some(ended_text(ended)),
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

/// "Support for this version ended on December 9."
fn ended_text(ended: &Ended) -> String {
    match ended {
        Ended::Support(month, day) => crate::when::day(*month, *day).map_or_else(
            || tr("Security fixes no longer arrive by themselves.").to_owned(),
            |day| fill(tr("Support for this version ended on {}."), &day),
        ),
        Ended::Weeks(weeks) => fill(
            tr("No newer version has reached this computer for {} weeks."),
            &weeks.to_string(),
        ),
    }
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
        Health::Ended(ended) => Some((
            tr("This version no longer gets security fixes"),
            ended_text(ended),
        )),
        Health::Checked(_) | Health::NotYet => None,
    }
}
