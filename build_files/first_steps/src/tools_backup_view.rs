// Control Center, Protect your files: the page. Not set up: how it works
// and Set up. Set up: where the copy stands (a copy under way with its
// progress, the last copy, what needs doing), a copy open in Files, then
// what it offers (files back, who is in it, the drive, its password), and
// the Backups app for copies on the network or online.

use super::*;
use crate::common::Standing;
use crate::i18n::tr_n;
use cosmic::widget::settings;
use sterenn_apps::backup_status::{BACKUP_DAYS, Problem};

pub const TEXTS: &[&str] = &[
    "The copies on “{}” are damaged",
    "Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.",
    "Start a new backup",
    "“{}” holds no copies of this backup",
    "Plug in the right drive, or start a new backup on this one.",
    "Checking the copies",
    "Part of the copies is checked once a month.",
    "Not set up yet.",
    "The backup’s settings could not be read.",
    "Set it up again with the same drive and password: the copies already on it are kept.",
    "The family’s files are only on this computer.",
    "Back up the whole family",
    "Every account and the Family folder, on a USB drive.",
    "Set up",
    "Other backups",
    "On the network or online",
    "Only your files, with the Backups app.",
    "Open",
    "First copy under way",
    "Backing up…",
    "{}’s files",
    "The Family folder",
    "{} of {}",
    "Getting ready…",
    "Stop",
    "Leave it plugged in during the copy.",
    "The family’s files are protected",
    "{} file could not be copied",
    "{} files could not be copied",
    "This computer’s disk may be failing. Earlier copies may still have what is missing.",
    "The backup drive is almost full",
    "{} left on “{}”: free up room on it, or choose a bigger drive.",
    "Last copy today at {}.",
    "Last copy yesterday at {}.",
    "Last copy {} day ago.",
    "Last copy {} days ago.",
    "The drive is plugged in.",
    "Back up now",
    "The backup drive is full",
    "Free up room on “{}”, or choose another drive.",
    "The family backup has no copy yet",
    "Plug in the drive “{}”: the copy starts by itself.",
    "Your last backup is {} day old",
    "Your last backup is {} days old",
    "Plug in the drive “{}”: the copy is made again by itself.",
    "The last copy did not work",
    "It starts again by itself the next time the drive is plugged in.",
    "{}’s copy from {} is open in Files",
    "The Family folder’s copy from {} is open in Files",
    "Copy what you want back from it, then close it.",
    "Close the copy",
    "Get files back",
    "A lost or deleted file, as it was on a past day.",
    "Get back…",
    "What is backed up",
    "Change…",
    "Where the copies go",
    "Password of the backup",
    "Keep it somewhere safe: it is needed to get your files back on another computer.",
    "Keep it safe: it gets your files back on another computer.",
    "Show",
    "Copy",
    "Close",
    "The drive is not plugged in.",
    "Backups",
];

/// A heading over its section, as "How it works"
pub fn heading<'a, M: 'a>(title: &'a str, section: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let space_xxs = theme::spacing().space_xxs;
    widget::column::with_capacity(2)
        .spacing(space_xxs)
        .push(
            text::heading(title)
                .apply(widget::container)
                .padding([space_xxs, 0, 0, 0]),
        )
        .push(section)
        .width(Length::Fill)
        .into()
}

/// A row: its symbol, its title and caption, its button
fn row<'a>(
    icon: &'static str,
    title: &'static str,
    caption: String,
    control: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut items = vec![
        common::state_icon(icon, false),
        common::label(title, caption),
    ];
    items.extend(control);
    settings::item_row(items)
        .spacing(theme::spacing().space_s)
        .into()
}

impl Page {
    /// The title and the words under it of the page shown in place of the
    /// tool's own (the set-up, Get files back)
    pub fn heading(&self) -> Option<(&'static str, &'static str)> {
        match self.view {
            View::Status => None,
            View::SetUp(_) => Some(Page::form_heading()),
            View::Restore(_) => Some(("Get files back", "Your files as they were on a past day.")),
        }
    }

    /// The buttons at the foot of the set-up and of Get files back
    pub fn foot(&self) -> Option<Element<'_, Message>> {
        match &self.view {
            View::Status => None,
            View::SetUp(form) => Some(self.form_foot(form)),
            View::Restore(restore) => Some(self.restore_foot(restore)),
        }
    }

    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(who) = &self.who {
            return Some(self.who_dialog(who));
        }
        let password = self.password.as_ref()?;
        Some(
            widget::dialog()
                .title(tr("Password of the backup"))
                .body(tr(
                    "Keep it somewhere safe: it is needed to get your files back on another computer.",
                ))
                .control(
                    text::monotext(password.clone())
                        .size(20)
                        .wrapping(Wrapping::Glyph)
                        .apply(widget::container)
                        .center_x(Length::Fill),
                )
                .primary_action(widget::button::standard(tr("Close")).on_press(Message::ClosePassword))
                .secondary_action(widget::button::standard(tr("Copy")).on_press(Message::CopyPassword))
                .into(),
        )
    }

    pub fn view(&self) -> Element<'_, Message> {
        match &self.view {
            View::SetUp(form) => return self.form_view(form),
            View::Restore(restore) => return self.restore_view(restore),
            View::Status => {}
        }
        // (until read: nothing, rather than Not set up for a moment)
        if !self.read {
            return widget::space::vertical().height(Length::Shrink).into();
        }
        let mut parts: Vec<Element<'_, Message>> = Vec::with_capacity(5);
        match &self.family {
            None => {
                parts.push(self.not_set_up());
                parts.push(crate::tool_steps::view(crate::tool_steps::BACKUP));
            }
            Some(family) => {
                parts.extend(self.open_card());
                parts.push(self.standing(family));
                if !crate::tools_account::child() {
                    parts.push(self.rows(family));
                }
            }
        }
        if self.deja_dup.is_some() {
            parts.push(heading(
                tr("Other backups"),
                settings::section().add(row(
                    "folder-remote-symbolic",
                    tr("On the network or online"),
                    tr("Only your files, with the Backups app.").to_owned(),
                    Some(
                        widget::button::standard(tr("Open"))
                            .on_press(Message::OpenDejaDup)
                            .into(),
                    ),
                )),
            ));
        }
        parts
            .into_iter()
            .fold(
                widget::column::with_capacity(5).spacing(theme::spacing().space_s),
                |column, part| column.push(part),
            )
            .into()
    }

    /// Not set up: Set up, suggested unless the Backups app already copies
    /// this account's files and the backup was never set up
    fn not_set_up(&self) -> Element<'_, Message> {
        let elsewhere = !self.lost && matches!(self.deja_dup, Some(Backup::Last(_)));
        let (standing, title, caption) = if self.lost {
            (
                Standing::Warns,
                tr("The backup’s settings could not be read.")
                    .trim_end_matches('.')
                    .to_owned(),
                tr(
                    "Set it up again with the same drive and password: the copies already on it are kept.",
                ),
            )
        } else if elsewhere {
            (
                Standing::Plain("system-users-symbolic"),
                tr("Back up the whole family").to_owned(),
                tr("Every account and the Family folder, on a USB drive."),
            )
        } else {
            (
                Standing::Warns,
                tr("Not set up yet.").trim_end_matches('.').to_owned(),
                tr("The family’s files are only on this computer."),
            )
        };
        let button = if elsewhere {
            widget::button::standard(tr("Set up"))
        } else {
            widget::button::suggested(tr("Set up"))
        };
        settings::section()
            .add(
                settings::item_row(vec![
                    common::standing_icon(standing),
                    common::two_lines(common::row_title(title).into(), caption.to_owned()),
                    common::admin_only(button.on_press(Message::SetUp).into()),
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
    }

    /// A copy open in Files, and the button that closes it
    fn open_card(&self) -> Option<Element<'_, Message>> {
        let (who, _) = self.open.as_ref()?;
        let title = if who == FAMILY {
            fill(
                tr("The Family folder’s copy from {} is open in Files"),
                &self.open_day,
            )
        } else {
            fill(
                &fill(tr("{}’s copy from {} is open in Files"), &self.name_of(who)),
                &self.open_day,
            )
        };
        let row = widget::row::with_capacity(3)
            .spacing(theme::spacing().space_s)
            .align_y(Alignment::Center)
            .push(common::state_icon("folder-open-symbolic", false))
            .push(common::two_lines(
                common::row_title(title).into(),
                tr("Copy what you want back from it, then close it.").to_owned(),
            ))
            .push(
                widget::button::suggested(tr("Close the copy"))
                    .on_press_maybe((!self.busy).then_some(Message::CloseCopy)),
            );
        Some(style::status_card(row, false, f32::INFINITY))
    }

    /// Where the copy stands: under way, or the last one and what to do
    fn standing<'a>(&'a self, family: &'a Family) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        if family.state.copying {
            return self.copying(family);
        }
        let name = &family.config.name;
        let now = (family.plugged && !self.busy).then(|| {
            common::admin_only(
                widget::button::standard(tr("Back up now"))
                    .on_press(Message::Now)
                    .into(),
            )
        });
        let last = family.last.as_ref().map(|(days, clock)| match days {
            0 => fill(tr("Last copy today at {}."), clock),
            1 => fill(tr("Last copy yesterday at {}."), clock),
            days => fill(
                tr_n("Last copy {} day ago.", "Last copy {} days ago.", *days),
                &days.to_string(),
            ),
        });
        let renew = (family.plugged && !self.busy).then(|| {
            common::admin_only(
                widget::button::standard(tr("Start a new backup"))
                    .on_press(Message::Renew)
                    .into(),
            )
        });
        let (standing, title, caption, control) = match (family.days(), family.state.problem) {
            _ if family.damaged() => (
                Standing::Warns,
                fill(tr("The copies on “{}” are damaged"), name),
                tr("Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.").to_owned(),
                renew,
            ),
            (_, Some(Problem::Other)) => (
                Standing::Warns,
                fill(tr("“{}” holds no copies of this backup"), name),
                tr("Plug in the right drive, or start a new backup on this one.").to_owned(),
                renew,
            ),
            (_, Some(Problem::Full)) => (
                Standing::Warns,
                tr("The backup drive is full").to_owned(),
                fill(tr("Free up room on “{}”, or choose another drive."), name),
                None,
            ),
            (_, Some(Problem::Failed)) => (
                Standing::Warns,
                tr("The last copy did not work").to_owned(),
                [
                    last.clone(),
                    Some(
                        tr("It starts again by itself the next time the drive is plugged in.")
                            .to_owned(),
                    ),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
                now,
            ),
            (None, _) => (
                Standing::Warns,
                tr("The family backup has no copy yet").to_owned(),
                fill(
                    tr("Plug in the drive “{}”: the copy starts by itself."),
                    name,
                ),
                now,
            ),
            (Some(days), _) if days > BACKUP_DAYS => (
                Standing::Warns,
                fill(
                    tr_n(
                        "Your last backup is {} day old",
                        "Your last backup is {} days old",
                        days,
                    ),
                    &days.to_string(),
                ),
                fill(
                    tr("Plug in the drive “{}”: the copy is made again by itself."),
                    name,
                ),
                now,
            ),
            (Some(_), _) if family.incomplete() => {
                let (title, caption) = super::files_missing(family);
                (Standing::Warns, title, caption, now)
            }
            (Some(_), _) if family.almost_full() => (
                Standing::Warns,
                tr("The backup drive is almost full").to_owned(),
                super::room_left(family),
                now,
            ),
            (Some(_), _) => (
                Standing::Good,
                tr("The family’s files are protected").to_owned(),
                match (&last, family.plugged) {
                    (Some(last), true) => format!("{last} {}", tr("The drive is plugged in.")),
                    (last, _) => last.clone().unwrap_or_default(),
                },
                now,
            ),
        };
        let mut items = vec![
            common::standing_icon(standing),
            common::status_text(title, caption),
        ];
        items.extend(control);
        settings::section()
            .add(settings::item_row(items).spacing(space_s))
            .into()
    }

    /// A copy under way: whose files, how far, Stop
    fn copying<'a>(&'a self, family: &'a Family) -> Element<'a, Message> {
        let state = &family.state;
        if state.checking {
            return self.checking();
        }
        let title = if family.last.is_none() {
            tr("First copy under way")
        } else {
            tr("Backing up…").trim_end_matches('…')
        };
        let whose = if state.who == FAMILY || state.who.is_empty() {
            tr("The Family folder").to_owned()
        } else {
            fill(tr("{}’s files"), &self.name_of(&state.who))
        };
        let of = |done: String, total: String| fill(&fill(tr("{} of {}"), &done), &total);
        let title = if state.count > 0 {
            let part = of(state.index.to_string(), state.count.to_string());
            format!("{title} · {whose} · {part}")
        } else {
            title.to_owned()
        };
        // (what to know meanwhile is on the drive's row)
        let (share, figures) = if state.total == 0 {
            (0.0, vec![tr("Getting ready…").to_owned()])
        } else {
            let share = state.done as f32 / state.total as f32;
            let mut figures = vec![
                common::percent(share),
                of(
                    crate::units::size(state.done),
                    crate::units::size(state.total),
                ),
            ];
            figures.extend(state.left.map(common::time_left));
            (share, figures)
        };
        let stop = common::admin_only(
            widget::button::standard(tr("Stop"))
                .on_press_maybe((!self.busy).then_some(Message::Stop))
                .into(),
        );
        settings::section()
            .add(
                settings::item_row(vec![
                    widget::progress_bar::indeterminate_circular()
                        .size(24.0)
                        .into(),
                    common::progress_text(title, share, figures),
                    stop,
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
    }

    /// The copy made, part of the copies read again
    fn checking<'a>(&'a self) -> Element<'a, Message> {
        let stop = common::admin_only(
            widget::button::standard(tr("Stop"))
                .on_press_maybe((!self.busy).then_some(Message::Stop))
                .into(),
        );
        settings::section()
            .add(
                settings::item_row(vec![
                    widget::progress_bar::indeterminate_circular()
                        .size(24.0)
                        .into(),
                    common::status_text(
                        tr("Checking the copies").to_owned(),
                        tr("Part of the copies is checked once a month.").to_owned(),
                    ),
                    stop,
                ])
                .spacing(theme::spacing().space_s),
            )
            .into()
    }

    /// What the backup offers: files back, who is in it, its drive, its
    /// password
    fn rows<'a>(&'a self, family: &'a Family) -> Element<'a, Message> {
        let config = &family.config;
        let change = |message: Message| {
            Some(common::admin_only(
                widget::button::standard(tr("Change…"))
                    .on_press(message)
                    .into(),
            ))
        };
        let mut who = self.who_line(&config.left_out, config.family);
        if family.state.size > 0 && self.sizes.is_none() && !self.people.is_empty() {
            who = format!(
                "{who} · {}",
                fill(
                    &fill(tr("{} of {}"), &crate::units::size(family.state.size)),
                    &crate::units::size(config.capacity),
                )
            );
        }
        let mut drive = if config.capacity > 0 {
            format!("{} · {}", config.name, crate::units::size(config.capacity))
        } else {
            config.name.clone()
        };
        // (pulled out, the copy picks up where it was the next time)
        if family.state.copying && !family.state.checking {
            drive = format!("{drive} · {}", tr("Leave it plugged in during the copy."));
        }
        settings::section()
            .add(row(
                "document-open-recent-symbolic",
                tr("Get files back"),
                tr("A lost or deleted file, as it was on a past day.").to_owned(),
                Some(
                    widget::button::standard(tr("Get back…"))
                        .on_press(Message::GetBack)
                        .into(),
                ),
            ))
            .add(row(
                "system-users-symbolic",
                tr("What is backed up"),
                who,
                change(Message::ChangeWho),
            ))
            .add(row(
                "drive-harddisk-usb-symbolic",
                tr("Where the copies go"),
                drive,
                change(Message::SetUp),
            ))
            .add_maybe(config.protected.then(|| {
                row(
                    "dialog-password-symbolic",
                    tr("Password of the backup"),
                    tr("Keep it safe: it gets your files back on another computer.").to_owned(),
                    Some(common::admin_only(
                        widget::button::standard(tr("Show"))
                            .on_press(Message::ShowPassword)
                            .into(),
                    )),
                )
            }))
            .into()
    }
}
