// Update's choices (updates_page.rs): the automatic updates on or off, on
// the Update page. The channel (stable or testing) and an older stable
// version, for experienced users.

use super::*;

impl Page {
    /// The "Automatic updates" switch, in a section of its own under the
    /// versions: for systems that follow a channel (paused on an older
    /// version, the paused row says it all), never on a child's account.
    /// Turned off, the warning at the top says so and keeps the button that
    /// turns them back on.
    pub(super) fn automatic_row<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Element<'a, Message>> {
        if status.channel()? == Channel::Pinned || crate::tools_account::child() {
            return None;
        }
        // Where it was put, while the change is made
        let on = match self.busy {
            Some(Busy::Automatic(on)) => on,
            _ => !status.health.off(),
        };
        let can_flip = self.busy.is_none();
        let toggler = widget::toggler(on);
        let toggler = if can_flip {
            toggler.on_toggle(Message::Automatic)
        } else {
            toggler
        };
        let row = crate::common::switch_row(
            settings::item_row(vec![
                state_icon("sterenn-automatic-updates-symbolic", false),
                two_lines(
                    row_title(tr("Automatic updates")).into(),
                    tr(if on && status.metered {
                        "They wait for a connection without a data limit."
                    } else {
                        "Recommended: security fixes arrive by themselves."
                    })
                    .to_owned(),
                ),
                crate::common::admin_only(toggler.into()),
            ])
            .spacing(space_s),
            tr("Automatic updates"),
            can_flip.then_some(Message::Automatic(!on)),
        );
        Some(crate::tools_details::with_command(
            row,
            Job::Automatic(!on).terminal(),
        ))
    }

    /// The "Get new features early" switch (stable or testing), for systems
    /// that follow a channel
    pub(super) fn channel_rows<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        let channel = status.channel()?;
        if channel == Channel::Pinned {
            return self.paused_rows(status, true, space_s);
        }
        // (while it switches, the download's row comes under it)
        let caption = if channel == Channel::Dev {
            tr("The dev channel, chosen in a terminal.")
        } else {
            tr("An update every day, sooner but less tested.")
        };
        // Where it was put, while the change is made
        let on = match self.busy {
            Some(Busy::Switching(early)) => early,
            _ => channel != Channel::Stable,
        };
        let can_flip = self.busy.is_none() && !status.rollback_queued;
        let toggler = widget::toggler(on);
        let toggler = if can_flip {
            toggler.on_toggle(Message::Early)
        } else {
            toggler
        };
        let switch = crate::common::switch_row(
            settings::item_row(vec![
                state_icon("applications-science-symbolic", false),
                two_lines(
                    row_title(tr("Get new features early")).into(),
                    caption.to_owned(),
                ),
                crate::common::admin_only(toggler.into()),
            ])
            .spacing(space_s),
            tr("Get new features early"),
            can_flip.then_some(Message::Early(!on)),
        );
        let mut rows = vec![crate::tools_details::with_command(
            switch,
            Job::Early(!on).terminal(),
        )];
        if self.downloading() {
            if let Some(row) = self.progress_row(space_s) {
                rows.push(row);
            }
        } else if let Some(staged) = status.staged.as_ref()
            && !status.rollback_queued
            && staged.channel() != status.booted.channel()
        {
            // The other channel's version, downloaded: the switch shows
            // where the next restart goes
            rows.push(
                settings::item_row(vec![
                    state_icon("system-reboot-symbolic", false),
                    two_lines(
                        row_title(tr("Takes effect at the next restart")).into(),
                        format!(
                            "{}. {}",
                            crate::when::version_full(&staged.version),
                            tr("Downloaded and checked. You can restart now or later.")
                        ),
                    ),
                    widget::button::suggested(tr("Restart"))
                        .on_press(Message::Restart)
                        .into(),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        Some(rows)
    }
}

impl Page {
    /// "An older version": the stable versions of past weeks, listed once
    /// "Choose…" is clicked (the previous version above is the one put
    /// forward)
    pub(super) fn older_rows<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Option<Vec<Element<'a, Message>>> {
        status.channel()?;
        let available = self.busy.is_none() && !status.rollback_queued;
        let current = status.staged.as_ref().unwrap_or(&status.booted).tag();
        let mut rows = vec![
            settings::item_row(vec![
                state_icon("document-open-recent-symbolic", false),
                two_lines(
                    row_title(tr("An older version")).into(),
                    tr("A past week’s version, without updates.").to_owned(),
                ),
                widget::button::standard(tr(if self.older.is_some() {
                    "Hide"
                } else {
                    "Choose…"
                }))
                .on_press_maybe(available.then_some(Message::ShowOlder))
                .into(),
            ])
            .spacing(space_s)
            .into(),
        ];
        let mut tags = self
            .older
            .iter()
            .flatten()
            .filter(|tag| Some(tag.as_str()) != current)
            .peekable();
        if self.older.is_some() && tags.peek().is_none() {
            rows.push(
                settings::item_row(vec![
                    widget::space::horizontal().width(24).into(),
                    crate::common::dim_caption(tr("No older version found.")).into(),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        for tag in tags {
            rows.push(
                settings::item_row(vec![
                    // In line with the title above, its symbol's place kept
                    widget::space::horizontal().width(24).into(),
                    row_title(fill(tr("Version of {}"), &date(tag)))
                        .width(Length::Fill)
                        .into(),
                    crate::common::admin_only(
                        widget::button::standard(tr("Use this one"))
                            .on_press_maybe(available.then(|| Message::Pin(tag.clone())))
                            .into(),
                    ),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        Some(rows)
    }
}

/// "stable-20261119" as a date in the session language
fn date(tag: &str) -> String {
    let digits = tag.trim_start_matches("stable-");
    let day = (digits.len() == 8 && digits.bytes().all(|b| b.is_ascii_digit()))
        .then(|| crate::when::day(digits[4..6].parse().ok()?, digits[6..].parse().ok()?))
        .flatten();
    day.unwrap_or_else(|| tag.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is not a date stays as it is (never a cut in the middle of it)
    #[test]
    fn writes_a_tag_as_a_date() {
        if crate::i18n::language().is_none() {
            assert_eq!(date("stable-20261119"), "November 19");
        }
        assert_eq!(date("stable"), "stable");
        assert_eq!(date("stable-2026"), "stable-2026");
        assert_eq!(date("stable-2026x119"), "stable-2026x119");
        assert_eq!(date("stable-20261319"), "stable-20261319");
    }
}
