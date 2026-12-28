// The "Other disks" tool (more.rs, disks.rs): one checkbox per disk, then
// Apply (checkboxes rather than switches, as nothing changes before
// Apply). Apply asks for the administrator password once (pkexec,
// sterenn-tools-helper disks), then says what could not be done and why, in
// the card of what did not work (failure.rs): what the helper told about a
// disk (a file still open on it, Windows not shut down), or that the helper
// itself failed.

use super::{Message, Page, State, refresh};
use crate::common::state_icon;
use crate::disks::{self, Disk, Status};
use crate::failure::{self, Failed, Failure};
use crate::i18n::{fill, tr};
use cosmic::app::Task;
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, cosmic_theme, theme};
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub enum DisksMessage {
    /// The tool was opened: the checkboxes show what is set now
    Open,
    Switch(String, bool),
    Apply,
    /// The card's "Try again": the checkboxes as they were asked, applied
    /// again
    Again,
    /// What the helper said (None: the password prompt was dismissed)
    Done(Option<Result<String, Failure>>),
    /// The state read since all of it worked
    Reread(State),
}

/// The list: the disks switched on, and what Apply was last asked for
#[derive(Default)]
pub struct DisksView {
    on: BTreeSet<String>,
    /// (once all of it worked, until the disks read since say so)
    applying: bool,
    /// The checkboxes as they were when Apply was pressed
    asked: BTreeSet<String>,
    /// What the card of a failure is called: the one disk to open, or the
    /// tool
    title: String,
}

fn switched_on(disks: &[Disk]) -> BTreeSet<String> {
    disks
        .iter()
        .filter(|disk| matches!(disk.status, Status::On { .. }))
        .map(|disk| disk.uuid.clone())
        .collect()
}

/// What Apply asks the helper for: "UUID=on" or "UUID=off" for each disk
/// whose switch (`wanted`: the disks switched on in the list) differs from
/// what is set now. Never a disk the switch cannot change (in /etc/fstab by
/// hand, encrypted, Windows' own).
fn changes(disks: &[Disk], wanted: &BTreeSet<String>) -> Vec<String> {
    let now = switched_on(disks);
    disks
        .iter()
        .filter(|disk| disk.switchable())
        .filter_map(|disk| {
            let on = wanted.contains(&disk.uuid);
            (on != now.contains(&disk.uuid))
                .then(|| format!("{}={}", disk.uuid, if on { "on" } else { "off" }))
        })
        .collect()
}

/// What the card of a failed Apply is called: "Open Data at startup" for
/// the one disk switched on, else the tool's name
fn title(disks: &[Disk], changes: &[String]) -> String {
    let one = match changes {
        [change] => change.strip_suffix("=on"),
        _ => None,
    };
    match one.and_then(|uuid| disks.iter().find(|disk| disk.uuid == uuid)) {
        Some(disk) => fill(tr("Open {} at startup"), &disk.name),
        None => tr("Other disks").to_owned(),
    }
}

/// pkexec sterenn-tools-helper disks UUID=on|off... What the helper said:
/// one line per disk it did not change, with why (disks::results). None:
/// the password prompt was dismissed. A failure: the helper could not be
/// run, or ended with an error without a word about a disk.
async fn apply(changes: Vec<String>) -> Option<Result<String, Failure>> {
    let output = tokio::process::Command::new("pkexec")
        .arg(disks::HELPER)
        .arg("disks")
        .args(changes)
        .stdin(std::process::Stdio::null())
        .output()
        .await;
    let output = match output {
        Ok(output) => output,
        Err(error) => return Some(Err(failure::local(&format!("pkexec: {error}")))),
    };
    applied(
        output.status.code(),
        &String::from_utf8_lossy(&output.stdout),
        &String::from_utf8_lossy(&output.stderr),
    )
}

/// The same, from how the helper ended (None: stopped by a signal) and
/// what it wrote
fn applied(code: Option<i32>, said: &str, error: &str) -> Option<Result<String, Failure>> {
    if failure::cancelled(code, error) {
        return None;
    }
    if code == Some(0) || !said.trim().is_empty() {
        return Some(Ok(said.to_owned()));
    }
    let status = code.map_or_else(
        || "stopped".to_owned(),
        |code| format!("exit status {code}"),
    );
    Some(Err(failure::local(&format!(
        "{error}\n{}: {status}",
        disks::HELPER
    ))))
}

impl Page {
    pub(super) fn disks_update(&mut self, message: DisksMessage) -> Task<Message> {
        let disks = self.state.as_ref().map(|state| state.disks.as_slice());
        match message {
            DisksMessage::Open => {
                if !self.disks.applying {
                    self.disks.on = switched_on(disks.unwrap_or_default());
                }
            }
            DisksMessage::Switch(uuid, on) => {
                if on {
                    self.disks.on.insert(uuid);
                } else {
                    self.disks.on.remove(&uuid);
                }
            }
            DisksMessage::Apply => {
                let disks = disks.unwrap_or_default();
                let changes = changes(disks, &self.disks.on);
                if changes.is_empty() {
                    return Task::none();
                }
                self.disks.applying = true;
                self.disks.asked = self.disks.on.clone();
                self.disks.title = title(disks, &changes);
                return Task::perform(apply(changes), |result| {
                    cosmic::Action::App(Message::Disks(DisksMessage::Done(result)))
                });
            }
            // (the list was read again since: only what is still to do)
            DisksMessage::Again => {
                if !self.disks.applying {
                    self.disks.on = self.disks.asked.clone();
                    return self.disks_update(DisksMessage::Apply);
                }
            }
            DisksMessage::Done(result) => {
                self.disks.applying = false;
                let again = Message::Disks(DisksMessage::Again);
                let title = self.disks.title.clone();
                let mut read: fn(State) -> Message = Message::State;
                let toast = match result {
                    None => return Task::none(),
                    Some(Err(failure)) => {
                        self.failed = Some(Failed::new(title, failure, again));
                        Task::none()
                    }
                    Some(Ok(output)) => {
                        let (notes, windows) = disks::results(&output, disks.unwrap_or_default());
                        for uuid in &windows {
                            disks::remember_windows(uuid);
                        }
                        if notes.is_empty() {
                            self.disks.applying = true;
                            read = |state| Message::Disks(DisksMessage::Reread(state));
                            self.toast("Done.")
                        } else {
                            // What the helper told about a disk: known, not
                            // a bug to report
                            let failure = failure::known(notes.join("\n"));
                            self.failed = Some(Failed::new(title, failure, again));
                            Task::none()
                        }
                    }
                };
                // The list then shows the disks as they are now (Page::update,
                // Message::State)
                return Task::batch([toast, refresh(read)]);
            }
            DisksMessage::Reread(state) => {
                self.disks.applying = false;
                return self.update(Message::State(state));
            }
        }
        Task::none()
    }

    /// The disks read again: the switches show what is set now
    pub(super) fn disks_reread(&mut self, disks: &[Disk]) {
        if !self.disks.applying {
            self.disks.on = switched_on(disks);
        }
    }

    /// The list of disks, each with its checkbox, then Apply
    pub(super) fn disks_list<'a>(&'a self, disks: &'a [Disk]) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        if disks.is_empty() {
            return settings::section()
                .add(
                    settings::item_row(vec![
                        state_icon("drive-harddisk-symbolic", false),
                        crate::common::label(tr("Other disks"), disks::summary(disks)),
                    ])
                    .spacing(space_s),
                )
                .into();
        }
        let idle = !self.disks.applying;
        let section = disks.iter().fold(settings::section(), |section, disk| {
            let icon = match disk.status {
                _ if disk.problem() => "dialog-warning-symbolic",
                Status::Encrypted { .. } => "system-lock-screen-symbolic",
                _ => "drive-harddisk-symbolic",
            };
            let ticked = self.disks.on.contains(&disk.uuid);
            let control: Element<'a, Message> = if disk.switchable() {
                let uuid = disk.uuid.clone();
                widget::checkbox(ticked)
                    .on_toggle_maybe(idle.then_some(move |on| {
                        Message::Disks(DisksMessage::Switch(uuid.clone(), on))
                    }))
                    .into()
            } else if disk.status == Status::ByHand {
                widget::space::horizontal().width(0).into()
            } else {
                crate::style::caption(tr("Not offered")).into()
            };
            let row = settings::item_row(vec![
                state_icon(icon, disk.problem()),
                crate::common::two_lines(
                    crate::common::row_title(disk.name.clone()).into(),
                    disk.caption(),
                ),
                control,
            ])
            .spacing(space_s);
            if disk.switchable() {
                section.add(crate::common::switch_row(
                    row,
                    disk.name.clone(),
                    idle.then(|| Message::Disks(DisksMessage::Switch(disk.uuid.clone(), !ticked))),
                ))
            } else {
                section.add(row)
            }
        });
        let changed = self.disks.on != switched_on(disks);
        let apply: Element<'a, Message> = if self.disks.applying {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(20.0))
                .push(text::body(tr("Working…")))
                .into()
        } else {
            crate::common::admin_only(
                widget::button::suggested(tr("Apply"))
                    .on_press_maybe(
                        (changed && self.busy.is_none())
                            .then_some(Message::Disks(DisksMessage::Apply)),
                    )
                    .into(),
            )
        };
        widget::column::with_capacity(3)
            .spacing(space_s)
            .push(section)
            .push(
                crate::style::dim_caption(tr(
                    "They open at every startup, always at the same place.",
                ))
                .wrapping(Wrapping::Word)
                .width(Length::Fill),
            )
            .push(
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(widget::space::horizontal().width(Length::Fill))
                    .push(apply),
            )
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(uuid: &str, status: Status) -> Disk {
        Disk {
            uuid: uuid.to_owned(),
            name: uuid.to_owned(),
            size: 1 << 40,
            ssd: true,
            fstype: "ext4".to_owned(),
            status,
        }
    }

    fn on() -> Status {
        Status::On {
            path: "/var/mnt/data".to_owned(),
            open: true,
        }
    }

    /// The helper runs as root: it is only asked for the switches that
    /// changed, and never for a disk the list does not let change
    #[test]
    fn asks_only_for_the_switches_that_changed() {
        let disks = [
            disk("AAAA-1111", Status::Off),
            disk("bbbb-2222", on()),
            disk("cccc-3333", Status::Off),
            disk("dddd-4444", on()),
            disk("eeee-5555", Status::ByHand),
            disk("ffff-6666", Status::Encrypted { bitlocker: true }),
            disk("gggg-7777", Status::Windows),
        ];
        assert_eq!(
            switched_on(&disks),
            BTreeSet::from(["bbbb-2222".to_owned(), "dddd-4444".to_owned()])
        );
        // Nothing touched: nothing to do
        assert!(changes(&disks, &switched_on(&disks)).is_empty());
        // One switched on, one switched off, the two others left alone.
        // The ones without a switch are never sent, even if "wanted"
        let wanted = BTreeSet::from(
            [
                "AAAA-1111",
                "dddd-4444",
                "eeee-5555",
                "ffff-6666",
                "gggg-7777",
                "unknown",
            ]
            .map(str::to_owned),
        );
        assert_eq!(changes(&disks, &wanted), ["AAAA-1111=on", "bbbb-2222=off"]);
        assert!(changes(&[], &wanted).is_empty());
    }

    /// The card is named after the one disk switched on, else after the tool
    #[test]
    fn names_the_card_of_a_failed_apply() {
        let disks = [disk("AAAA-1111", Status::Off), disk("bbbb-2222", on())];
        let asked = |changes: &[&str]| -> String {
            let changes: Vec<String> = changes.iter().map(|change| (*change).to_owned()).collect();
            title(&disks, &changes)
        };
        assert_eq!(
            asked(&["AAAA-1111=on"]),
            fill(tr("Open {} at startup"), "AAAA-1111")
        );
        for changes in [
            &["bbbb-2222=off"][..],
            &["AAAA-1111=on", "bbbb-2222=off"],
            &["cccc-3333=on"],
            &[],
        ] {
            assert_eq!(asked(changes), tr("Other disks"), "{changes:?}");
        }
    }

    /// As in more_jobs.rs: Apply waits for the disks read since
    #[test]
    fn apply_waits_for_the_disks_read_since() {
        let (mut page, _) = Page::new();
        let done = Message::Disks(DisksMessage::Done(Some(Ok(String::new()))));
        let _ = page.update(done);
        let _ = page.update(Message::State(State::default()));
        assert!(page.disks.applying);
        let _ = page.update(Message::Disks(DisksMessage::Reread(State::default())));
        assert!(!page.disks.applying);
    }

    /// However the helper ends, it is told: what it said about a disk as
    /// it is, anything else as a failure with what it wrote. Only a
    /// dismissed password prompt says nothing.
    #[test]
    fn tells_how_the_helper_ended() {
        assert_eq!(applied(Some(0), "", ""), Some(Ok(String::new())));
        // A disk it could not open: its line, whatever the exit status
        let said = "AAAA-1111 busy\n";
        assert_eq!(applied(Some(1), said, ""), Some(Ok(said.to_owned())));
        let dismissed = "Error executing command as another user: Request dismissed";
        assert_eq!(applied(Some(126), "", dismissed), None);
        assert_eq!(applied(Some(127), "", "Not authorized"), None);
        // The helper is missing, crashed or was stopped: a failure, with
        // what there is to report
        for (code, error, kept) in [
            (
                Some(127),
                "pkexec: sterenn-tools-helper: not found",
                "not found",
            ),
            (Some(1), "Traceback (most recent call last)", "Traceback"),
            (Some(101), "thread 'main' panicked", "exit status 101"),
            (None, "", "stopped"),
        ] {
            match applied(code, " \n", error) {
                Some(Err(failure)) => {
                    assert!(failure.details.contains(kept), "{:?}", failure.details);
                    assert!(
                        !matches!(
                            failure.cause,
                            failure::Cause::Offline | failure::Cause::Server
                        ),
                        "{:?}",
                        failure.cause
                    );
                }
                other => panic!("{code:?} {error:?}: {other:?}"),
            }
        }
    }
}
