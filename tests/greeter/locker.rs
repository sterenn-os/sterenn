// The same as greeter.rs, on the lock screen.

#[cfg(test)]
mod sterenn_tests {
    use super::*;
    use cosmic::Application;
    use cosmic::iced::futures::StreamExt;
    use cosmic::iced::keyboard::{Key, Modifiers, key::Named};

    /// Enter, and what it answers to PAM
    async fn enter(app: &mut App, answers: &mut mpsc::Receiver<String>) -> Option<String> {
        let key = common::Message::Key(Modifiers::empty(), Key::Named(Named::Enter), None);
        let task = app.update(Message::Common(key));
        if let Some(mut stream) = cosmic::iced::runtime::task::into_stream(task) {
            let all = async { while stream.next().await.is_some() {} };
            let _ = tokio::time::timeout(Duration::from_millis(100), all).await;
        }
        answers.try_recv().ok()
    }

    /// PAM starts. Its question comes a little later
    fn pam_starts(app: &mut App) -> mpsc::Receiver<String> {
        let (sender, answers) = mpsc::channel(16);
        let _ = app.update(Message::Channel(sender));
        answers
    }

    fn locks(app: &mut App) {
        let _ = app.update(Message::Lock);
        let _ = app.update(Message::SessionLockEvent(SessionLockEvent::Locked));
        assert!(matches!(app.state, State::Locked { .. }));
    }

    /// A lock screen that was just given a password
    async fn answered() -> App {
        let user = pwd::Passwd::from_name("root").unwrap().unwrap();
        let flags = Flags {
            user_data: UserData::from(user),
            user_icon: None,
            lockfile_opt: None,
            logind_available: true,
        };
        let (mut app, _) = App::init(Core::default(), flags);
        locks(&mut app);
        let mut answers = pam_starts(&mut app);
        let asked = common::Message::Prompt("Password:".to_owned(), true, Some(String::new()));
        let _ = app.update(Message::Common(asked));
        assert_eq!(
            enter(&mut app, &mut answers).await,
            None,
            "an empty password"
        );
        for letter in ["o", "k"] {
            let key = Key::Character(letter.into());
            let key = common::Message::Key(Modifiers::empty(), key, Some(letter.into()));
            let _ = app.update(Message::Common(key));
        }
        assert_eq!(enter(&mut app, &mut answers).await.as_deref(), Some("ok"));
        assert_eq!(enter(&mut app, &mut answers).await, None, "sent twice");
        app
    }

    #[tokio::test]
    async fn enter_alone_does_not_open_the_next_lock() {
        let mut app = answered().await;
        let _ = app.update(Message::Unlock);
        let _ = app.update(Message::SessionLockEvent(SessionLockEvent::Unlocked));
        locks(&mut app);
        let mut answers = pam_starts(&mut app);
        assert_eq!(enter(&mut app, &mut answers).await, None);
    }

    #[tokio::test]
    async fn a_refused_password_is_not_sent_again() {
        let mut app = answered().await;
        let _ = app.update(Message::Error("Wrong".to_owned()));
        let mut answers = pam_starts(&mut app);
        assert_eq!(enter(&mut app, &mut answers).await, None);
    }
}
