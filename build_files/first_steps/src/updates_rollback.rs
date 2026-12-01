// Sterenn OS Tools, Go back (updates_page.rs): the version that starts at
// the next restart, the one set aside, the previous version and its button,
// said with their days ("the version of 27 November") rather than their
// numbers; then how it works.

use super::*;

/// "Back to the version of 27 November at the next restart"
pub(super) fn back_to(version: &str) -> String {
    match crate::when::version_day(version) {
        Some(day) => fill(tr("Back to the version of {} at the next restart"), &day),
        None => fill(
            tr("Back to {} at the next restart"),
            &shown_version(version),
        ),
    }
}

/// "The version of 28 November is set aside"
fn set_aside(version: &str) -> String {
    match crate::when::version_day(version) {
        Some(day) => fill(tr("The version of {} is set aside"), &day),
        None => fill(tr("Version {} is set aside"), &shown_version(version)),
    }
}

impl Page {
    /// Going back: the version that starts at the next restart, the one
    /// set aside, the previous version and its button; then how it works
    pub(super) fn rollback<'a>(&'a self, status: &'a Status, space_s: u16) -> Element<'a, Message> {
        let idle = self.busy.is_none();
        let mut section = settings::section();
        if status.rollback_queued {
            if let Some(previous) = &status.previous {
                section = section.add(
                    settings::item_row(vec![
                        state_icon("system-reboot-symbolic", false),
                        two_lines(
                            row_title(back_to(&previous.version)).into(),
                            tr("Your files and settings stay as they are. The version you leave will not be installed again: updates start again with the next one.").to_owned(),
                        ),
                        widget::button::suggested(tr("Restart"))
                            .on_press(Message::Restart)
                            .into(),
                    ])
                    .spacing(space_s),
                );
            }
            return section.into();
        }
        if let Some(held) = &status.held {
            section = section.add(
                settings::item_row(vec![
                    state_icon("media-playback-pause-symbolic", false),
                    two_lines(
                        row_title(set_aside(held)).into(),
                        tr("You went back from it, so it will not be installed again. Updates start again with the next version.").to_owned(),
                    ),
                ])
                .spacing(space_s),
            );
        }

        let Some(previous) = &status.previous else {
            if status.held.is_none() {
                section = section.add(
                    settings::item_row(vec![
                        standing_icon(Standing::Good),
                        two_lines(
                            row_title(tr("No previous version")).into(),
                            tr("This computer has only ever run this version.").to_owned(),
                        ),
                    ])
                    .spacing(space_s),
                );
            }
            return section.into();
        };
        let button: Element<'a, Message> = if self.busy == Some(Busy::RollingBack) {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            crate::common::admin_only(
                widget::button::standard(tr("Go back to it"))
                    .on_press_maybe(idle.then_some(Message::Rollback))
                    .into(),
            )
        };
        section = section.add(
            settings::item_row(vec![
                state_icon("edit-undo-symbolic", false),
                two_lines(
                    row_title(crate::when::version(&previous.version)).into(),
                    tr("The one before the last update.").to_owned(),
                ),
                button,
            ])
            .spacing(space_s),
        );
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(section)
            .push(crate::tool_steps::view(crate::tool_steps::ROLLBACK))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_named_by_its_day() {
        assert_eq!(
            back_to("45.20261127.1"),
            "Back to the version of November 27 at the next restart"
        );
        assert_eq!(
            set_aside("45.20261128"),
            "The version of November 28 is set aside"
        );
    }

    #[test]
    fn a_version_without_a_day_keeps_its_number() {
        assert_eq!(back_to("45.1"), "Back to F45.1 at the next restart");
        assert_eq!(set_aside("dev-abc1234"), "Version dev-abc1234 is set aside");
    }
}
