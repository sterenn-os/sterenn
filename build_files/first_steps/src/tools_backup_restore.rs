// Control Center, Protect your files: Get files back. Whose files (an
// administrator picks anyone in the copy, another adult their own, and the
// Family folder, an administrator also the drive's other copies, made on
// another computer or of someone no longer backed up), from when (the
// copies on the drive, newest first). The copy then opens in Files, as it
// was, read only. Nothing is changed: the person copies what they want
// back, then closes it.

use super::*;
use cosmic::widget::settings;
use sterenn_apps::accounts_seen::Accounts;

pub const TEXTS: &[&str] = &[
    "Get files back",
    "Your files as they were on a past day.",
    "Whose?",
    "From when?",
    "Reading the copies…",
    "Plug in the drive “{}”",
    "The copies are on it.",
    "No copy of these files yet.",
    "The copies could not be read.",
    "Older copies",
    "{} more",
    "Show",
    "Copies of the last days, weeks and months.",
    "Open in Files",
    "Opening the copy…",
    "Choose a date.",
    "Family",
    "Others",
    "{}’s files, from the computer “{}”",
    "The Family folder, from the computer “{}”",
    "{}’s files, no longer backed up",
    "The files of an earlier account “{}”",
    "The Family folder, no longer backed up",
];

/// The copies listed at first, as many as fit with Older copies. The others
/// behind it
const SHOWN: usize = 4;

/// Why there is no list of copies
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Missing {
    Drive,
    Unread,
}

pub struct Restore {
    pub who: String,
    /// None: being read
    pub copies: Option<Result<Vec<Snapshot>, Missing>>,
    picked: Option<usize>,
    all: bool,
    pub opening: bool,
    /// Since when each account has its name, to tell its copies from those
    /// of one removed that had the same
    accounts: Accounts,
}

impl Restore {
    pub fn new(who: String) -> Self {
        Restore {
            who,
            copies: None,
            picked: None,
            all: false,
            opening: false,
            accounts: Accounts::load(),
        }
    }

    /// Whether these copies are not those of the account that has the name
    fn earlier(&self, who: &str, tag: &str) -> bool {
        status::backup_files::account_tag(who, self.accounts.since(who)) != tag
    }

    /// The drive is not plugged in: its copies are read once it is
    pub fn waits_for_drive(&self) -> bool {
        matches!(self.copies, Some(Err(Missing::Drive)))
    }

    fn chosen(&self) -> Option<&Snapshot> {
        let copies = self.copies.as_ref()?.as_ref().ok()?;
        copies.get(self.picked?)
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Who(String),
    Pick(usize),
    All,
    Open,
}

impl Page {
    pub(super) fn restore_update(&mut self, message: Message) -> Task<super::Message> {
        let View::Restore(restore) = &mut self.view else {
            return Task::none();
        };
        match message {
            Message::Who(who) => {
                let close = self.close_given_up();
                self.view = View::Restore(Restore::new(who.clone()));
                let dates = self.ask(
                    Asked::Dates(who.clone()),
                    super::Message::Restore(Message::Who(who.clone())),
                    words(&["dates", &who]),
                    None,
                );
                return Task::batch([close, dates]);
            }
            Message::Pick(n) => restore.picked = Some(n),
            Message::All => restore.all = true,
            Message::Open => {
                let Some(copy) = restore.chosen().cloned() else {
                    return Task::none();
                };
                restore.opening = true;
                let who = restore.who.clone();
                self.opens += 1;
                return self.ask(
                    Asked::Open(self.opens),
                    super::Message::Restore(Message::Open),
                    words(&["open", &who, &copy.id]),
                    None,
                );
            }
        }
        Task::none()
    }

    pub(super) fn restore_view<'a>(&'a self, restore: &'a Restore) -> Element<'a, super::Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        // Whose: the accounts' pictures, then the Family folder's symbol,
        // then the drive's other copies
        let mut whose = self.whose();
        if self.others == Some(true) {
            whose.push(OTHERS.to_owned());
        }
        let person = |who: &String| -> Element<'a, Message> {
            let picked = *who == restore.who;
            let name = match who.as_str() {
                FAMILY => tr("Family").to_owned(),
                OTHERS => tr("Others").to_owned(),
                _ => self.name_of(who),
            };
            let pick = Message::Who(who.clone());
            let size = style::PICTURE;
            let picture = self
                .people
                .iter()
                .find(|person| person.login == *who)
                .and_then(|person| person.picture.clone());
            let symbol = if who == OTHERS {
                "drive-removable-media-symbolic"
            } else {
                "folder-publicshare-symbolic"
            };
            let button = match picture {
                Some(handle) => style::picture_button(handle, size, picked, name.clone(), pick),
                None => style::round_button(
                    // (no accent color on a choice: its ring says it is picked)
                    style::plain_disc(symbol, size),
                    size,
                    picked,
                    name.clone(),
                    pick,
                ),
            };
            widget::column::with_capacity(2)
                .spacing(space_xxs)
                .align_x(Alignment::Center)
                .push(button)
                .push(if picked {
                    style::caption_heading(name)
                } else {
                    style::caption(name)
                })
                .width(Length::Fixed(72.0))
                .into()
        };
        let people = whose
            .iter()
            .fold(
                widget::row::with_capacity(whose.len()).spacing(space_s),
                |row, who| row.push(person(who)),
            )
            .apply(widget::container)
            .center_x(Length::Fill)
            .padding([space_s, space_m]);
        let name = self
            .family
            .as_ref()
            .map_or(String::new(), |family| family.config.name.clone());
        let plain = |title: String, caption: Option<&str>, busy: bool| {
            let mut items = vec![common::two_lines(
                common::row_title(title).into(),
                caption.unwrap_or_default().to_owned(),
            )];
            if busy {
                items.push(crate::overview::spinner());
            }
            settings::section().add(settings::item_row(items).spacing(space_s))
        };
        let dates: Element<'a, Message> = match &restore.copies {
            None => plain(tr("Reading the copies…").to_owned(), None, true).into(),
            Some(Err(Missing::Drive)) => plain(
                fill(tr("Plug in the drive “{}”"), &name),
                Some(tr("The copies are on it.")),
                false,
            )
            .into(),
            Some(Err(Missing::Unread)) => {
                plain(tr("The copies could not be read.").to_owned(), None, false).into()
            }
            Some(Ok(copies)) if copies.is_empty() => {
                plain(tr("No copy of these files yet.").to_owned(), None, false).into()
            }
            Some(Ok(copies)) => {
                let shown = if restore.all { copies.len() } else { SHOWN };
                let mut list = settings::section();
                for (n, copy) in copies.iter().take(shown).enumerate() {
                    // (another computer's copy, or of someone gone: whose)
                    let label: Element<'a, Message> = match &copy.from {
                        Some((host, tag)) => common::two_lines(
                            text::body(copy.said.clone()).into(),
                            self.other_whose(restore, host, tag),
                        ),
                        None => text::body(copy.said.clone()).width(Length::Fill).into(),
                    };
                    list = list.add(common::switch_row(
                        settings::item_row(vec![
                            label,
                            widget::radio("", n, restore.picked, Message::Pick).into(),
                        ])
                        .spacing(space_s),
                        copy.said.clone(),
                        Some(Message::Pick(n)),
                    ));
                }
                if copies.len() > shown {
                    list = list.add(
                        settings::item_row(vec![
                            common::two_lines(
                                common::row_title(tr("Older copies")).into(),
                                fill(tr("{} more"), &(copies.len() - shown).to_string()),
                            ),
                            widget::button::standard(tr("Show"))
                                .on_press(Message::All)
                                .into(),
                        ])
                        .spacing(space_s),
                    );
                }
                list.into()
            }
        };
        let when = widget::column::with_capacity(2)
            .spacing(space_xxs)
            .push(dates)
            .push(
                dim_caption(tr("Copies of the last days, weeks and months."))
                    .wrapping(Wrapping::Word),
            );
        let body: Element<'a, Message> = widget::column::with_capacity(2)
            .spacing(space_s)
            .push(view::heading(tr("Whose?"), settings::section().add(people)))
            .push(view::heading(tr("From when?"), when))
            .into();
        body.map(super::Message::Restore)
    }

    /// Whose one of the drive's other copies is: another computer's, or
    /// of someone this computer no longer backs up
    fn other_whose(&self, restore: &Restore, host: &str, tag: &str) -> String {
        let who = status::backup_files::tag_owner(tag).unwrap_or_default();
        let here = self
            .family
            .as_ref()
            .is_some_and(|family| family.config.computer == host);
        let computer = status::backup_files::computer_name(host);
        match (who == FAMILY, here) {
            (true, true) => tr("The Family folder, no longer backed up").to_owned(),
            (true, false) => fill(tr("The Family folder, from the computer “{}”"), computer),
            // (removed since, and another account has the same name)
            (false, true)
                if restore.earlier(&who, tag)
                    && self.people.iter().any(|person| person.login == who) =>
            {
                fill(tr("The files of an earlier account “{}”"), &who)
            }
            (false, true) => fill(tr("{}’s files, no longer backed up"), &self.name_of(&who)),
            (false, false) => fill(
                &fill(
                    tr("{}’s files, from the computer “{}”"),
                    &self.name_of(&who),
                ),
                computer,
            ),
        }
    }

    /// Cancel, and Open in Files once a date is picked
    pub(super) fn restore_foot<'a>(&'a self, restore: &'a Restore) -> Element<'a, super::Message> {
        let ready = restore.chosen().is_some() && !restore.opening;
        let waiting = if restore.opening {
            tr("Opening the copy…")
        } else if ready || !matches!(restore.copies, Some(Ok(_))) {
            ""
        } else {
            tr("Choose a date.")
        };
        widget::row::with_capacity(4)
            .spacing(theme::spacing().space_s)
            .align_y(Alignment::Center)
            .push_maybe(restore.opening.then(crate::overview::spinner))
            .push(dim_caption(waiting).width(Length::Fill))
            .push(widget::button::standard(tr("Cancel")).on_press(super::Message::Cancel))
            .push(
                widget::button::suggested(tr("Open in Files"))
                    .on_press_maybe(ready.then_some(super::Message::Restore(Message::Open))),
            )
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copies_of_an_earlier_account() {
        let host = sterenn_apps::host::Host::new("restore-earlier");
        host.write(
            "/var/lib/sterenn/accounts.json",
            r#"{"v":2,"accounts":{"lea":{"uid":1001,"version":"a","since":5},"tom":{"uid":1002,"version":"a"}}}"#,
        );
        let restore = Restore::new("lea".to_owned());
        assert!(restore.earlier("lea", "account-lea") && !restore.earlier("lea", "account-lea@5"));
        assert!(!restore.earlier("tom", "account-tom") && restore.earlier("tom", "account-tom@5"));
    }
}
