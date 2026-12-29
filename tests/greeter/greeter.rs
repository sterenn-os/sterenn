// The keys that no password field took, on the login screen: with several
// screens they go to the password all the same. Added at the end of the
// source by build_files/greeter/build.sh, for its tests only.

#[cfg(test)]
mod sterenn_tests {
    use super::*;
    use cosmic::Application;
    use cosmic::iced::keyboard::{Key, Modifiers, key::Named};

    const ENTER: Key = Key::Named(Named::Enter);

    /// A login screen that asks for a password, and what it sends to greetd
    fn login_screen() -> (App, tokio::sync::mpsc::Receiver<Request>) {
        let flags = Flags {
            user_datas: Vec::new(),
            user_icons: Vec::new(),
            sessions: HashMap::new(),
            greeter_config: CosmicGreeterConfig::default(),
            greeter_config_handler: None,
            logind_available: true,
        };
        let (mut app, _) = App::init(Core::default(), flags);
        let (sender, receiver) = tokio::sync::mpsc::channel(16);
        app.greetd_sender = Some(sender);
        app.socket_state = SocketState::Open;
        asks(&mut app, "Password:", Some(String::new()));
        (app, receiver)
    }

    fn asks(app: &mut App, prompt: &str, value: Option<String>) {
        let prompt = common::Message::Prompt(prompt.to_owned(), value.is_some(), value);
        let _ = app.update(Message::Question(prompt));
    }

    fn press(app: &mut App, key: Key, text: Option<&str>) {
        let key = common::Message::Key(Modifiers::empty(), key, text.map(Into::into));
        let _ = app.update(Message::Common(key));
    }

    fn write(app: &mut App, word: &str) {
        for letter in word.chars().map(|letter| letter.to_string()) {
            press(app, Key::Character(letter.as_str().into()), Some(&letter));
        }
    }

    /// The passwords and other answers sent to greetd
    async fn sent(receiver: &mut tokio::sync::mpsc::Receiver<Request>) -> Vec<String> {
        tokio::time::sleep(Duration::from_millis(50)).await;
        std::iter::from_fn(|| receiver.try_recv().ok())
            .filter_map(|request| match request {
                Request::PostAuthMessageResponse { response } => response,
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn enter_sends_what_was_written_once() {
        let (mut app, mut receiver) = login_screen();
        press(&mut app, ENTER, None);
        assert!(sent(&mut receiver).await.is_empty(), "an empty password");
        write(&mut app, "secreT!!");
        press(&mut app, Key::Named(Named::Backspace), None);
        // (held a little long)
        for _ in 0..3 {
            press(&mut app, ENTER, None);
        }
        assert_eq!(sent(&mut receiver).await, ["secreT!"]);
        let _ = app.update(Message::Error("Wrong".to_owned()));
        press(&mut app, ENTER, None);
        assert!(sent(&mut receiver).await.is_empty(), "sent again");
    }

    #[tokio::test]
    async fn enter_is_for_what_is_open_above_the_password() {
        for open in [
            Message::Shutdown,
            Message::Restart,
            Message::DropdownToggle(Dropdown::User),
            Message::DropdownToggle(Dropdown::Session),
            Message::EnterUser(true, String::new()),
        ] {
            let (mut app, mut receiver) = login_screen();
            write(&mut app, "secret");
            let shown = format!("{open:?}");
            let _ = app.update(open);
            press(&mut app, ENTER, None);
            assert!(sent(&mut receiver).await.is_empty(), "with {shown}");
        }
    }

    #[tokio::test]
    async fn each_question_gets_its_own_answer() {
        let (mut app, mut receiver) = login_screen();
        write(&mut app, "secret");
        // (a fingerprint reader only says something)
        asks(&mut app, "Place your finger on the reader", None);
        press(&mut app, ENTER, None);
        assert!(sent(&mut receiver).await.is_empty(), "nothing was asked");
        asks(&mut app, "New password:", Some(String::new()));
        write(&mut app, "new");
        press(&mut app, ENTER, None);
        asks(&mut app, "Again:", Some(String::new()));
        press(&mut app, ENTER, None);
        assert_eq!(sent(&mut receiver).await, ["new"]);
    }
}
