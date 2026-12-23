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
    /// What the helper handed over (None: no password was given)
    Given(Option<Result<Vec<u8>, failure::Failure>>),
    /// The window back in front, unlocked: whether polkit still remembers
    /// the password
    Remembered(bool),
}

/// The accounts, and the computers linked to this one, read in the
/// background
pub(super) fn load() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(|| {
                (accounts(), parental_linked::Linked::read_with_pictures())
            })
            .await
            .unwrap_or_default()
        },
        |(accounts, linked)| cosmic::Action::App(Message::Accounts(accounts, Box::new(linked))),
    )
}

/// Saves a child's rules (pkexec asks for a parent's password)
pub(super) fn save(user: String, rules: Rules) -> Task<Message> {
    let user_shown = user.clone();
    let args = vec![HELPER.to_owned(), "set".to_owned(), user];
    let json = rules.to_json();
    Task::perform(failure::run("pkexec", args, Some(json)), move |result| {
        cosmic::Action::App(Message::Saved(user_shown.clone(), rules.clone(), result))
    })
}

/// The files, from the helper (pkexec asks for a parent's password unless
/// polkit remembers it), then the accounts
fn hand_over() -> Task<Message> {
    let args = vec![HELPER.to_owned(), "read".to_owned()];
    Task::perform(failure::output("pkexec", args, None, true), |result| {
        cosmic::Action::App(Message::Access(AccessMessage::Given(result)))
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

    /// Rules just saved: read as saved from now on
    pub(super) fn saved(user: &str, rules: &Rules) {
        parental_files::update(&parental_rules::config_path(user), rules.to_json());
    }

    pub(super) fn access_update(&mut self, message: AccessMessage) -> Task<Message> {
        match message {
            AccessMessage::Unlock => {
                self.card = None;
                self.busy = true;
                return hand_over();
            }
            AccessMessage::Given(result) => {
                // (busy: only "Unlock…" while locked)
                if self.locked() {
                    self.busy = false;
                }
                match result {
                    Some(Ok(output)) => {
                        parental_files::give(&output);
                        return load();
                    }
                    Some(Err(failure)) => {
                        self.card = Some(Card::new(tr("Unlock…"), failure, Retry::Unlock));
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
        self.frame(
            app_icon(),
            tr(self.first_title()).to_owned(),
            Some(tr("Each child’s screen time, bedtime, websites and apps.").to_owned()),
            card,
        )
    }
}
