// Update: the first row when no new version waits, above the version
// running and its Check now. It says whether updates go through
// (updates_checked.rs): up to date, not checked yet or not for a while,
// failing, turned off, with the button that turns them back on, or a
// version that no longer gets fixes. Off and failing stay above a version
// found or waiting (turned off, checking is up to the family). The alerts
// say it with the same words (tools_status.rs).

use super::*;
use crate::i18n::tr_n;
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
    "The last check that went through was {} day ago.",
    "The last check that went through was {} days ago.",
    "This version no longer gets security fixes",
    "Support for this version ended on {}.",
    "No newer version has reached this computer for {} week.",
    "No newer version has reached this computer for {} weeks.",
    "Not checked for {} day",
    "Not checked for {} days",
];

impl Page {
    /// Where updates stand when nothing waits (Check now is on the version's
    /// row under it)
    pub(super) fn health_row<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Element<'a, Message> {
        let (standing, title, said) = match status.went_back_from() {
            // (what keeps updates from coming first)
            Some(version) if !status.health.warns() => {
                let (title, caption) = went_back(version);
                (Standing::Warns, title, Some(tr(caption).to_owned()))
            }
            _ => words(&status.health),
        };
        settings::item_row(vec![
            standing_icon(standing),
            status_text(title, said.unwrap_or_default()),
        ])
        .spacing(space_s)
        .into()
    }

    /// Above a version found or waiting: updates turned off or failing,
    /// which that version does not change (None: they go through)
    pub(super) fn warning_row<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Element<'a, Message>> {
        if !matches!(status.health, Health::Off(_) | Health::Failing(_)) {
            return None;
        }
        // Paused on an older version: its own row says nothing comes, and
        // Resume updates turns them back on too
        if status.health.off() && status.channel() == Some(Channel::Pinned) {
            return None;
        }
        let (standing, title, said) = words(&status.health);
        let mut row = vec![
            standing_icon(standing),
            status_text(title, said.unwrap_or_default()),
        ];
        // (the version's own button stays the main one)
        if status.health.off() {
            row.push(self.turn_on_button());
            return Some(crate::tools_details::with_command(
                settings::item_row(row).spacing(space_s),
                Job::Automatic(true).terminal(),
            ));
        }
        Some(settings::item_row(row).spacing(space_s).into())
    }

    fn turn_on_button<'a>(&self) -> Element<'a, Message> {
        if self.busy == Some(Busy::Automatic(true)) {
            return widget::progress_bar::indeterminate_circular().into();
        }
        crate::common::admin_only(
            widget::button::standard(tr("Turn them back on"))
                .on_press_maybe(self.busy.is_none().then_some(Message::Automatic(true)))
                .into(),
        )
    }
}

/// A version that did not start here, in the words of Go back's page
pub fn went_back(version: &str) -> (String, &'static str) {
    (
        rollback::set_aside(version),
        "It never showed the login screen: this computer went back.",
    )
}

/// The row's symbol, title and words after the version
fn words(health: &Health) -> (Standing, String, Option<String>) {
    match health {
        Health::Checked(checked) => (
            Standing::Good,
            tr("Your computer is up to date").to_owned(),
            checked_text(checked),
        ),
        // When it last went through is in the title: the caption says why
        Health::NotRecently(checked) => (
            Standing::Plain("document-open-recent-symbolic"),
            fill(
                tr_n(
                    "Not checked for {} day",
                    "Not checked for {} days",
                    checked.days_ago.unsigned_abs(),
                ),
                &checked.days_ago.to_string(),
            ),
            Some(tr("The computer looks for an update every day, once online.").to_owned()),
        ),
        Health::NotYet => (
            Standing::Plain("document-open-recent-symbolic"),
            tr("Not checked yet").to_owned(),
            Some(tr("The computer looks for an update every day, once online.").to_owned()),
        ),
        Health::Failing(since) => (
            Standing::Warns,
            tr("Updates are not going through").to_owned(),
            Some(failing_text(since.as_ref())),
        ),
        Health::Off(ended) => (
            Standing::Warns,
            tr("Automatic updates are turned off").to_owned(),
            Some(off_text(ended.as_ref())),
        ),
        Health::Ended(ended) => (
            Standing::Warns,
            tr("This version no longer gets security fixes").to_owned(),
            Some(ended_text(ended)),
        ),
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

/// Off for months, or past the end of support: the second sentence says so
fn off_text(ended: Option<&Ended>) -> String {
    let off = tr("Security fixes no longer arrive by themselves.");
    match ended.map(ended_text) {
        Some(why) if why != off => format!("{off} {why}"),
        _ => off.to_owned(),
    }
}

/// "Support for this version ended on December 9."
fn ended_text(ended: &Ended) -> String {
    match ended {
        Ended::Support(month, day) => crate::when::day(*month, *day).map_or_else(
            || tr("Security fixes no longer arrive by themselves.").to_owned(),
            |day| fill(tr("Support for this version ended on {}."), &day),
        ),
        Ended::Weeks(weeks) => fill(
            tr_n(
                "No newer version has reached this computer for {} week.",
                "No newer version has reached this computer for {} weeks.",
                weeks.unsigned_abs(),
            ),
            &weeks.to_string(),
        ),
    }
}

/// The alert when updates do not go through (None: they do),
/// with how urgent it is (tools_status.rs)
pub fn alert(health: &Health) -> Option<(&'static str, String)> {
    match health {
        Health::Off(ended) => Some((
            tr("Automatic updates are turned off"),
            off_text(ended.as_ref()),
        )),
        Health::Failing(since) => Some((
            tr("Updates are not going through"),
            match since {
                Some(since) => fill(
                    tr_n(
                        "The last check that went through was {} day ago.",
                        "The last check that went through was {} days ago.",
                        since.days_ago.unsigned_abs(),
                    ),
                    &since.days_ago.to_string(),
                ),
                None => tr("No check has gone through yet.").to_owned(),
            },
        )),
        Health::Ended(ended) => Some((
            tr("This version no longer gets security fixes"),
            ended_text(ended),
        )),
        Health::Checked(_) | Health::NotRecently(_) | Health::NotYet => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_why_fixes_end() {
        assert_eq!(
            ended_text(&Ended::Support(12, 9)),
            "Support for this version ended on December 9."
        );
        assert_eq!(
            ended_text(&Ended::Weeks(8)),
            "No newer version has reached this computer for 8 weeks."
        );
        // Turned off: the reason comes after the warning
        assert_eq!(
            off_text(None),
            "Security fixes no longer arrive by themselves."
        );
        assert_eq!(
            off_text(Some(&Ended::Weeks(8))),
            "Security fixes no longer arrive by themselves. \
             No newer version has reached this computer for 8 weeks."
        );
    }

    /// No green tick, and no warning either
    #[test]
    fn a_check_long_ago_is_said_plainly() {
        let checked = Checked {
            month: 11,
            day: 27,
            time: "04:02".to_owned(),
            days_ago: 9,
        };
        let (standing, title, _) = words(&Health::NotRecently(checked.clone()));
        assert!(matches!(standing, Standing::Plain(_)));
        assert_eq!(title, "Not checked for 9 days");
        assert_eq!(alert(&Health::NotRecently(checked)), None);
    }
}
