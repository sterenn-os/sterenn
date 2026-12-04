// Sterenn OS Tools, Update and Go back (updates_page.rs): "Restart" asks
// first, as the restart into the firmware settings does, since the other
// windows close without a word.

use super::*;

pub const TEXTS: &[&str] = &[
    "Restart",
    "The computer restarts now. Save your work first.",
    "Restart now",
    "Cancel",
];

impl Page {
    /// The question before the restart, while it is asked
    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        self.asking_restart.then(|| {
            widget::dialog()
                .title(tr("Restart"))
                .body(tr("The computer restarts now. Save your work first."))
                .primary_action(
                    widget::button::suggested(tr("Restart now")).on_press(Message::RestartNow),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::CancelRestart),
                )
                .into()
        })
    }

    /// Whether Escape or the back button takes the question back first
    pub fn asking_restart(&self) -> bool {
        self.asking_restart
    }

    pub(super) fn restart(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Restart => self.asking_restart = true,
            Message::CancelRestart => self.asking_restart = false,
            Message::RestartNow => {
                self.asking_restart = false;
                return failure::launch(
                    "systemctl",
                    &["reboot"],
                    tr("Restart"),
                    Message::RestartNow,
                    Message::Failed,
                );
            }
            _ => {}
        }
        Task::none()
    }
}
