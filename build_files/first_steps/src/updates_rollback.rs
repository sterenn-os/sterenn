// Control Center, Go back (updates_page.rs): the version that starts at
// the next restart with the button that cancels it, the one set aside, the
// previous version and its button, said with their days and numbers ("the
// version of 27 November (F45.20261127.1)"); then how it works. A version
// chosen in the boot menu gets a button that keeps it.

use super::*;

/// "Back to the version of 27 November at the next restart"
fn back_to(version: &str) -> String {
    match crate::when::version_named(version) {
        Some(named) => fill(tr("Back to the version of {} at the next restart"), &named),
        None => fill(
            tr("Back to {} at the next restart"),
            &shown_version(version),
        ),
    }
}

/// "The version of 28 November is set aside"
fn set_aside(version: &str) -> String {
    match crate::when::version_named(version) {
        Some(named) => fill(tr("The version of {} is set aside"), &named),
        None => fill(tr("Version {} is set aside"), &shown_version(version)),
    }
}

/// "You started the version of 17 November"
fn started(version: &str) -> String {
    match crate::when::version_named(version) {
        Some(named) => fill(tr("You started the version of {}"), &named),
        None => fill(tr("You started version {}"), &shown_version(version)),
    }
}

/// What the next restart does when a version chosen in the boot menu
/// is not kept
fn starts_again(version: &str) -> String {
    match crate::when::version_named(version) {
        Some(named) => fill(
            tr("Chosen at startup. At the next restart, the version of {} starts again."),
            &named,
        ),
        None => fill(
            tr("Chosen at startup. At the next restart, version {} starts again."),
            &shown_version(version),
        ),
    }
}

/// "Keep the version of 17 November"
fn keep(version: &str) -> String {
    match crate::when::version_named(version) {
        Some(named) => fill(tr("Keep the version of {}"), &named),
        None => fill(tr("Keep version {}"), &shown_version(version)),
    }
}

/// What keeping it does to the other version
fn kept(other: &str) -> String {
    match crate::when::version_named(other) {
        Some(named) => fill(
            tr(
                "It starts every time from now on. The version of {} is set aside: updates start again with the next one.",
            ),
            &named,
        ),
        None => fill(
            tr(
                "It starts every time from now on. Version {} is set aside: updates start again with the next one.",
            ),
            &shown_version(other),
        ),
    }
}

impl Page {
    /// When the next restart starts another version than the one running,
    /// on the Update and Go back pages: after "Go back to it", the restart
    /// that does it; after choosing the previous version in the boot menu,
    /// the button that keeps it
    pub(super) fn queued_rows<'a>(
        &'a self,
        status: &'a Status,
        space_s: u16,
    ) -> Vec<Element<'a, Message>> {
        let Some(previous) = &status.previous else {
            return Vec::new();
        };
        if !status.started_by_hand {
            let cancel: Element<'a, Message> = if self.busy == Some(Busy::Cancelling) {
                widget::progress_bar::indeterminate_circular().into()
            } else {
                crate::common::admin_only(
                    widget::button::standard(tr("Cancel"))
                        .on_press_maybe(self.busy.is_none().then_some(Message::CancelRollback))
                        .into(),
                )
            };
            return vec![
                settings::item_row(vec![
                    state_icon("system-reboot-symbolic", false),
                    two_lines(
                        row_title(back_to(&previous.version)).into(),
                        tr("Your files stay. Updates start again with the next version.")
                            .to_owned(),
                    ),
                    widget::row::with_capacity(2)
                        .spacing(theme::spacing().space_xs)
                        .align_y(Alignment::Center)
                        .push(cancel)
                        .push(
                            widget::button::suggested(tr("Restart"))
                                .on_press_maybe(self.busy.is_none().then_some(Message::Restart)),
                        )
                        .into(),
                ])
                .spacing(space_s)
                .into(),
            ];
        }
        let button: Element<'a, Message> = if self.busy == Some(Busy::Keeping) {
            widget::progress_bar::indeterminate_circular().into()
        } else {
            crate::common::admin_only(
                widget::button::standard(tr("Keep it"))
                    .on_press_maybe(self.busy.is_none().then_some(Message::Keep))
                    .into(),
            )
        };
        vec![
            settings::item_row(vec![
                state_icon("dialog-information-symbolic", false),
                two_lines(
                    row_title(started(&status.booted.version)).into(),
                    starts_again(&previous.version),
                ),
            ])
            .spacing(space_s)
            .into(),
            settings::item_row(vec![
                state_icon("object-select-symbolic", false),
                two_lines(
                    row_title(keep(&status.booted.version)).into(),
                    kept(&previous.version),
                ),
                button,
            ])
            .spacing(space_s)
            .into(),
        ]
    }

    /// Going back: the version that starts at the next restart, the one
    /// set aside, the previous version and its button; then how it works
    pub(super) fn rollback<'a>(&'a self, status: &'a Status, space_s: u16) -> Element<'a, Message> {
        let idle = self.busy.is_none();
        let mut section = settings::section();
        if status.rollback_queued {
            return section.extend(self.queued_rows(status, space_s)).into();
        }
        if let Some(held) = &status.held {
            section = section.add(
                settings::item_row(vec![
                    state_icon("media-playback-pause-symbolic", false),
                    two_lines(
                        row_title(set_aside(held)).into(),
                        tr(if status.held_by_itself {
                            "It never showed the login screen: this computer went back."
                        } else {
                            "You went back from it: it will not be installed again."
                        })
                        .to_owned(),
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
                    row_title(crate::when::version_full(&previous.version)).into(),
                    // What goes back with it, said before the click
                    format!(
                        "{} {}",
                        tr("The one before the last update."),
                        tr("Accounts, passwords and Wi-Fi networks changed since then go back to how they were.")
                    ),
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
    fn a_version_is_named_by_its_day_and_number() {
        assert_eq!(
            back_to("45.20261127.1"),
            "Back to the version of November 27 (F45.20261127.1) at the next restart"
        );
        assert_eq!(
            set_aside("45.20261128"),
            "The version of November 28 (F45.20261128) is set aside"
        );
    }

    #[test]
    fn a_version_without_a_day_keeps_its_number() {
        assert_eq!(back_to("45.1"), "Back to F45.1 at the next restart");
        assert_eq!(set_aside("dev-abc1234"), "Version dev-abc1234 is set aside");
        assert_eq!(keep("45.1"), "Keep version F45.1");
        assert_eq!(
            kept("45.1"),
            "It starts every time from now on. Version F45.1 is set aside: updates start again with the next one."
        );
    }

    /// The previous version chosen in the boot menu: the one running, and
    /// the one that would start again
    #[test]
    fn a_version_chosen_at_startup_is_named_by_its_day_and_number() {
        assert_eq!(
            started("45.20261117"),
            "You started the version of November 17 (F45.20261117)"
        );
        assert_eq!(
            starts_again("45.20261201"),
            "Chosen at startup. At the next restart, the version of December 1 (F45.20261201) starts again."
        );
        assert_eq!(
            keep("45.20261117"),
            "Keep the version of November 17 (F45.20261117)"
        );
        assert_eq!(
            kept("45.20261201"),
            "It starts every time from now on. The version of December 1 (F45.20261201) is set aside: updates start again with the next one."
        );
        assert_eq!(started("45.1"), "You started version F45.1");
    }
}
