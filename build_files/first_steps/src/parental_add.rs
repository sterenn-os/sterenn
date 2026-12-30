// Parental controls: what "Add a child account" does. The page opens
// afresh, Next goes from the account to the rules it starts with, and Create
// runs the helper's add-child with them. Its two steps are drawn in
// parental_add_view.rs and parental_add_rules.rs.

use super::*;

impl App {
    /// The page, empty, with a picture picked for the new child
    pub(super) fn show_add(&mut self) -> Task<Message> {
        self.name.clear();
        self.password.clear();
        let (waiting, faces) = faces();
        self.faces = waiting;
        // A different picture for each new child, to change at will
        self.face = self
            .faces
            .get(self.accounts.len() * 7 % self.faces.len().max(1))
            .map(|face| face.path.clone());
        self.kids.clear();
        self.kids_open = false;
        self.draft = Rules::to_start_with();
        self.add_rules = false;
        self.editing = None;
        self.wrong = None;
        self.page = Page::Add;
        let typing = widget::text_input::focus(field_id());
        // The usual applications are ticked for the new account
        if self.apps.is_none() {
            return Task::batch([faces, typing, load_apps()]);
        }
        Task::batch([faces, typing])
    }

    /// The account made by the helper (pkexec), with the rules set
    pub(super) fn create(&mut self) -> Task<Message> {
        if !self.add_rules || !self.account_ready() {
            return Task::none();
        }
        // A time still being typed counts. One that cannot be read says
        // what to type instead, and nothing is made
        if self.editing.is_some() {
            let _ = self.commit();
        }
        if self.wrong.is_some() {
            return Task::none();
        }
        let name = self.name.trim().to_owned();
        let taken: Vec<String> = self.accounts.iter().map(|a| a.user.clone()).collect();
        let user = user_from_name(&name, &taken);
        self.busy = true;
        let mut args = vec![
            HELPER.to_owned(),
            "add-child".to_owned(),
            user.clone(),
            name,
        ];
        if let Some(face) = &self.face {
            args.push(face.to_string_lossy().into_owned());
        }
        // The usual applications and the apps for children (allowed before
        // they are installed)
        let mut allowed = self.usual_apps();
        allowed.extend(self.kids.iter().cloned());
        let rules = Rules::new_child_from(&self.draft, allowed);
        let input = format!("{}\n{}", self.password, rules.to_json());
        self.new_child = Some(Account {
            user: user.clone(),
            name: self.name.trim().to_owned(),
            rules: Some(rules),
            avatar: self
                .face
                .as_deref()
                .and_then(|face| style::round_picture(face, 192)),
            ..Account::default()
        });
        self.card = None;
        // (then the apps for children are installed)
        let more = !self.kids_to_install().is_empty();
        let run = after_close::step(more, failure::run("pkexec", args, Some(input)));
        let run = after_close::told(tr("Add a child account"), run);
        Task::perform(run, move |result| {
            cosmic::Action::App(Message::Created(user.clone(), result))
        })
    }

    /// The new account's page once it is made, or what did not work
    pub(super) fn created(&mut self, user: String, result: Outcome) -> Task<Message> {
        self.busy = false;
        match result {
            Some(Ok(())) => {
                self.password.clear();
                self.add_rules = false;
                // (its page shows it as it was made, then as it is read)
                self.accounts.extend(self.new_child.take());
                self.page = Page::Child(user);
                self.tabs.choose_first();
                let kids = self.kids_to_install();
                if kids.is_empty() {
                    return self.reload();
                }
                let toast = self.toast("Installing the apps for children…");
                return Task::batch([self.reload(), toast, install_kids_apps(kids)]);
            }
            Some(Err(failure)) => {
                self.failed(tr("Add a child account"), failure, Retry::Create);
            }
            None => {}
        }
        Task::none()
    }
}
