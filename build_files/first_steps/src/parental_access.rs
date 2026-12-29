// Parental controls: what the parent's window reads and saves. A parent
// (an administrator) reads the files where they are. On another account,
// an adult's or a child's, the window opens locked: a parent's password
// unlocks it (the helper hands the files over, parental_files.rs), and it
// locks again when it comes back in front once polkit no longer remembers
// that password (a few minutes).

use super::*;
use sterenn_apps::{parental_files, system};

/// The polkit action of the helper: its password is remembered a few minutes
const MANAGE: &str = "io.github.sterenn_os.parental.manage";

#[derive(Clone, Debug)]
pub(super) enum AccessMessage {
    /// "Unlock…"
    Unlock,
    /// What the helper handed over, asked for then (None: no password was
    /// given)
    Given(Instant, failure::Printed),
    /// The window back in front, unlocked: whether polkit still remembers
    /// the password
    Remembered(bool),
}

/// The accounts, and the computers linked to this one, read in the
/// background
pub(super) fn load() -> Task<Message> {
    load_since(Instant::now())
}

/// The same, from files that were read since then
fn load_since(since: Instant) -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                (accounts(), parental_linked::Linked::read_with_pictures())
            })
            .await
            .unwrap_or_default()
        },
        move |(accounts, linked)| {
            cosmic::Action::App(Message::Loaded(since, accounts, Box::new(linked)))
        },
    )
}

/// A child's rules changed in this window
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Change {
    pub(super) rules: Rules,
    /// The rules they were made from, as they were read: what another parent
    /// or a linked computer changes meanwhile stays. None: there were none,
    /// or they were damaged
    pub(super) from: Option<Rules>,
    /// None until then
    pub(super) saved: Option<Instant>,
}

/// Saves a child's rules (pkexec asks for a parent's password)
fn save(user: String, change: &Change) -> Task<Message> {
    let args = vec![HELPER.to_owned(), "set".to_owned(), user.clone()];
    let from = change
        .from
        .as_ref()
        .map_or("null".to_owned(), Rules::to_json);
    let lines = change.rules.to_json() + "\n" + &from + "\n";
    let rules = change.rules.clone();
    Task::perform(
        failure::output("pkexec", args, Some(lines), true),
        move |result| cosmic::Action::App(Message::Saved(user.clone(), rules.clone(), result)),
    )
}

/// The files, from the helper (pkexec asks for a parent's password unless
/// polkit remembers it), then the accounts
fn hand_over() -> Task<Message> {
    let since = Instant::now();
    let args = vec![HELPER.to_owned(), "read".to_owned()];
    Task::perform(failure::output("pkexec", args, None, true), move |result| {
        cosmic::Action::App(Message::Access(AccessMessage::Given(since, result)))
    })
}

/// Whether polkit still remembers the password typed for this window,
/// asked without a prompt
fn remembered() -> Task<Message> {
    Task::perform(
        async {
            tokio::process::Command::new("pkcheck")
                .args(["--action-id", MANAGE, "--process"])
                .arg(std::process::id().to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .await
                .is_ok_and(|status| status.success())
        },
        |remembered| cosmic::Action::App(Message::Access(AccessMessage::Remembered(remembered))),
    )
}

impl App {
    /// Whether the parent's window waits for a parent's password
    pub(super) fn locked(&self) -> bool {
        matches!(self.mode, Mode::Parent { .. }) && !system::is_admin() && !parental_files::given()
    }

    /// The accounts read again (the window back in front, Back): not while
    /// locked. Once unlocked, as long as polkit remembers the password
    pub(super) fn refresh(&self) -> Task<Message> {
        if self.locked() {
            Task::none()
        } else if parental_files::given() {
            remembered()
        } else {
            load()
        }
    }

    /// The accounts read again after a change: once unlocked, the files
    /// handed over again (polkit remembers the password just typed)
    pub(super) fn reload(&self) -> Task<Message> {
        if parental_files::given() {
            hand_over()
        } else {
            load()
        }
    }

    /// A child's new rules, shown at once and saved one change at a time (the
    /// password is asked once, then remembered for a few minutes)
    pub(super) fn change(&mut self, user: String, rules: Rules) -> Task<Message> {
        // Never over rules that could not be read: they would be lost
        if Rules::unreadable(&user) {
            return load();
        }
        let from = match self.changed.get(&user) {
            Some(waiting) if waiting.saved.is_none() => waiting.from.clone(),
            _ => self
                .account(&user)
                .filter(|account| !account.damaged)
                .and_then(|account| account.rules.clone()),
        };
        let saved = None;
        self.save_change(user, Change { rules, from, saved })
    }

    /// The same, from the rules this change was made from
    pub(super) fn save_change(&mut self, user: String, change: Change) -> Task<Message> {
        if let Some(account) = self.accounts.iter_mut().find(|a| a.user == user) {
            account.rules = Some(change.rules.clone());
        }
        self.changed.insert(user, change);
        if self.saving {
            return Task::none();
        }
        self.save_next()
    }

    /// Saves the next rules changed, if any
    fn save_next(&mut self) -> Task<Message> {
        let mut changed = self.changed.iter();
        let next = changed.find(|(_, change)| change.saved.is_none());
        self.saving = next.is_some();
        match next {
            Some((user, change)) => save(user.clone(), change),
            None => Task::none(),
        }
    }

    pub(super) fn saved(
        &mut self,
        user: String,
        rules: Rules,
        result: failure::Printed,
    ) -> Task<Message> {
        self.saving = false;
        if let Some(Ok(written)) = &result {
            let written = String::from_utf8_lossy(written);
            let written = Rules::from_json(&written).unwrap_or_else(|| rules.clone());
            // Read as saved from now on
            parental_files::update(&parental_rules::config_path(&user), written.to_json());
            // (locked meanwhile, the window has no account any more)
            let mut account = self.accounts.iter_mut().find(|a| a.user == user);
            if let Some(account) = &mut account {
                account.damaged = false;
            }
            if let Some(change) = self.changed.get_mut(&user) {
                if change.rules == rules {
                    if let Some(account) = account {
                        account.rules = Some(written.clone());
                    }
                    change.rules = written;
                    change.saved = Some(Instant::now());
                } else {
                    // Changed again meanwhile: saved next
                    change.from = Some(rules);
                }
            }
            return self.save_next();
        }
        // Canceled or failed: show what is saved, at once (the next change is
        // made to it). A failed save is tried again with the last rules
        let (saved, mut changed) = std::mem::take(&mut self.changed)
            .into_iter()
            .partition(|(_, change)| change.saved.is_some());
        self.changed = saved;
        for user in changed.keys() {
            if let Some(account) = self.accounts.iter_mut().find(|a| a.user == *user) {
                account.rules = Rules::load(user);
            }
        }
        self.close_undone();
        if let Some(Err(failure)) = result
            && let Some(change) = changed.remove(&user)
        {
            self.failed(
                tr("Saving the settings"),
                failure,
                Retry::Save(user, Box::new(change)),
            );
            // (another parent may have removed the rules)
            return self.reload();
        }
        load()
    }

    /// The accounts read since then, with the rules changed here later: what
    /// was read does not have them, and the next change would undo them
    pub(super) fn with_changes(
        &mut self,
        mut accounts: Vec<Account>,
        since: Instant,
    ) -> Vec<Account> {
        self.changed
            .retain(|_, change| change.saved.is_none_or(|saved| saved >= since));
        for account in &mut accounts {
            let Some(change) = self.changed.get(&account.user) else {
                continue;
            };
            account.rules = Some(change.rules.clone());
            if change.saved.is_some() {
                account.damaged = false;
                parental_files::update(
                    &parental_rules::config_path(&account.user),
                    change.rules.to_json(),
                );
            }
        }
        accounts
    }

    pub(super) fn access_update(&mut self, message: AccessMessage) -> Task<Message> {
        match message {
            AccessMessage::Unlock => {
                self.card = None;
                self.busy = true;
                return hand_over();
            }
            AccessMessage::Given(since, result) => {
                // (busy: only "Unlock…" while locked)
                if self.locked() {
                    self.busy = false;
                }
                match result {
                    Some(Ok(output)) => {
                        parental_files::give(&output);
                        return load_since(since);
                    }
                    Some(Err(failure)) => {
                        self.failed(tr("Unlock…"), failure, Retry::Unlock);
                    }
                    None => {}
                }
            }
            // Read again on the pages that list the accounts, as for a
            // parent
            AccessMessage::Remembered(true) => {
                if matches!(
                    self.page,
                    Page::Home | Page::Family | Page::Checkup | Page::Links
                ) {
                    return hand_over();
                }
            }
            // Locked again: nothing read stays shown
            AccessMessage::Remembered(false) => {
                parental_files::forget();
                self.accounts.clear();
                self.linked = parental_linked::Linked::default();
                self.linking.close();
                self.accounts_read = false;
                self.card = None;
                self.removing = None;
                self.kids_open = false;
                return self.code_update(CodeMessage::Close);
            }
        }
        Task::none()
    }

    /// The window of an account that is not a parent's, until a parent's
    /// password
    pub(super) fn locked_page(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        // Whose password, by name when one person is the administrator, as
        // in Tools
        let whose = match system::admin_names() {
            [name] => fill(tr("{}’s password unlocks them for a few minutes."), name),
            _ => tr("A parent’s password unlocks them for a few minutes.").to_owned(),
        };
        let mut unlock = widget::button::suggested(tr("Unlock…"));
        if !self.busy {
            unlock = unlock.on_press(Message::Access(AccessMessage::Unlock));
        }
        let card = style::status_card(
            widget::row::with_capacity(3)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(style::symbol("changes-prevent-symbolic", 24))
                .push(
                    widget::column::with_capacity(2)
                        .push(style::row_title(tr("For parents only").to_owned()))
                        .push(style::dim_caption(whose).wrapping(Wrapping::Word))
                        .width(Length::Fill),
                )
                .push(unlock),
            false,
            f32::INFINITY,
        );
        let what = style::dim_caption(tr("Each child’s screen time, bedtime, websites and apps."))
            .wrapping(Wrapping::Word);
        self.first_frame(vec![what.into()], None, card)
    }
}
