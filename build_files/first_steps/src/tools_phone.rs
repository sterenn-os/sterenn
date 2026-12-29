// Control Center, Your phone: an Android phone linked once with KDE
// Connect (its photos, files both ways, its notifications here), an iPhone
// with LocalSend and a cable. Each account links its own phones. A parent
// can turn it off for a child (Parental controls).

use super::*;
use crate::phone_link::{self, Pair};
use std::path::PathBuf;
use std::time::Duration;

pub const TEXTS: &[&str] = &[
    "Which phone?",
    "Link it once",
    "Install KDE Connect on the phone",
    "Scan this code with its camera: Google Play opens. KDE Connect is free.",
    "Open it, on the same Wi-Fi",
    "On the phone, this computer is called “{}”.",
    "Link it here",
    "Press Link next to your phone, then check the code.",
    "Phones nearby",
    "Looking for phones on your Wi-Fi…",
    "KDE Connect must be open on the phone.",
    "Found on your Wi-Fi.",
    "Link…",
    "Photos and files over Wi-Fi",
    "Install LocalSend on the iPhone",
    "Scan this code with its camera. LocalSend is free.",
    "Open LocalSend here and on the iPhone",
    "On the same Wi-Fi.",
    "Open LocalSend",
    "Send",
    "On the iPhone, pick the photos, then this computer: they arrive in Downloads. It works the other way too.",
    "With a cable",
    "Unlock the iPhone and press Trust: its photos show in Files.",
    "Unlock it and allow access.",
    "Open Files",
    "An iPhone keeps its notifications to itself: they cannot show here.",
    "Connected. Battery {}%.",
    "Away, or its Wi-Fi is off. It comes back by itself.",
    "Ring",
    "Unlink…",
    "Photos of the phone",
    "The phone’s files could not be opened.",
    "Its camera folder opens in Files: copy the ones you want.",
    "Open",
    "Send files to the phone",
    "They arrive in its Downloads. From the phone: Share, then KDE Connect.",
    "Send…",
    "Notifications of the phone",
    "Messages and calls show here, and you can answer messages.",
    "Another phone",
    "Another Android phone, or an iPhone.",
    "Add…",
    "More options",
    "Remote control, commands and more, in KDE Connect.",
    "Open KDE Connect",
    "Link “{}”",
    "Accept on the phone. It shows the same code:",
    "Not the same code? Press Cancel: it is another phone.",
    "Cancel",
    "“{}” asks to be linked",
    "Link only if the phone shows the same code:",
    "Refuse",
    "Link",
    "Unlink “{}”?",
    "It will no longer see this computer. You can link it again later.",
    "Unlink",
    "Choose the files to send",
    "Linking a phone is off",
    "A parent turned it off for this account. Photos can still come by cable.",
];

const KDECONNECT_QR: &str = "/usr/share/sterenn/kdeconnect-qr.svg";
const LOCALSEND_QR: &str = "/usr/share/sterenn/localsend-qr.svg";
const LOCALSEND: &str = "org.localsend.localsend_app";
/// What KDE Connect knows is read again this often while the page shows
const EVERY: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Android,
    Iphone,
}

#[derive(Clone, Debug)]
pub enum Message {
    /// The page was opened: phones that are on answer again
    Opened,
    Read(Result<phone_link::State, String>),
    /// The same as the page opens, and how many answers KDE Connect had
    /// given when it was asked
    ReadFirst(usize, Result<phone_link::State, String>),
    Kind(usize),
    Link(String),
    Accept(String),
    /// Refuses a phone that asked, or stops linking one
    Cancel(String),
    Ring(String),
    Unlink(String),
    ConfirmUnlink(String),
    KeepLinked,
    Photos(String),
    /// The phone's camera folder, once its files are mounted
    PhotosFolder(String, Result<PathBuf, String>),
    Send(String),
    Chosen(String, Vec<PathBuf>),
    Notifications(String, bool),
    /// What KDE Connect was asked is done, or not: the card's title and
    /// what tries again
    Done(String, Box<Message>, Result<(), String>),
    /// "Another phone", then back to the phones linked
    Add,
    CloseSetup,
    OpenKdeConnect,
    OpenLocalSend,
    OpenFiles,
    Failed(Box<Failed<Message>>),
}

pub struct Page {
    kind: Option<Kind>,
    /// "Another phone": the setup again, with a phone linked
    adding: bool,
    /// What KDE Connect knows. None until it answered
    state: Option<phone_link::State>,
    reading: bool,
    /// How many times KDE Connect answered what was asked from here
    asked: usize,
    /// The phone asked from here, until it says yes or no
    linking: Option<String>,
    /// The phone being told no: a list read meanwhile still says it asks
    given_up: Option<String>,
    /// The question before a phone is unlinked
    unlinking: Option<String>,
    /// A parent turned it off for this child: KDE Connect is never asked
    off: bool,
    failed: Option<Failed<Message>>,
}

impl Page {
    pub fn new() -> Self {
        Page {
            kind: None,
            adding: false,
            state: None,
            reading: false,
            asked: 0,
            linking: None,
            given_up: None,
            unlinking: None,
            off: turned_off(),
            failed: None,
        }
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// The tool was opened: phones are asked to answer, and the list read
    pub fn opened(&mut self) -> Task<Message> {
        self.update(Message::Opened)
    }

    /// The list read again while the page shows
    pub fn subscription(&self) -> cosmic::iced::Subscription<Message> {
        if self.off {
            return cosmic::iced::Subscription::none();
        }
        // (read at once after each thing asked from here)
        crate::common::changes(EVERY, || read(false))
            .with(self.asked)
            .map(|(_, read)| Message::Read(read))
    }

    fn read(&mut self) -> Task<Message> {
        if self.off || self.reading {
            return Task::none();
        }
        self.reading = true;
        let asked = self.asked;
        Task::perform(
            async move {
                tokio::task::spawn_blocking(|| read(true))
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()))
            },
            move |result| cosmic::Action::App(Message::ReadFirst(asked, result)),
        )
    }

    /// Asks KDE Connect something in the background. A card if it fails
    fn ask(
        &self,
        title: &str,
        retry: Message,
        call: impl FnOnce() -> Result<(), String> + Send + 'static,
    ) -> Task<Message> {
        let title = title.to_owned();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(call)
                    .await
                    .unwrap_or_else(|error| Err(error.to_string()))
            },
            move |result| {
                cosmic::Action::App(Message::Done(
                    title.clone(),
                    Box::new(retry.clone()),
                    result,
                ))
            },
        )
    }

    fn launch(&self, program: &str, args: &[&str], title: String, retry: Message) -> Task<Message> {
        failure::launch(program, args, title, retry, Message::Failed)
    }

    fn phone(&self, id: &str) -> Option<&phone_link::Phone> {
        self.state
            .as_ref()?
            .phones
            .iter()
            .find(|phone| phone.id == id)
    }

    fn name(&self, id: &str) -> String {
        self.phone(id)
            .map_or_else(|| id.to_owned(), |phone| phone.name.clone())
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Opened => return self.read(),
            Message::ReadFirst(asked, read) => {
                self.reading = false;
                // (older than an answer: the list is read again since)
                if asked == self.asked {
                    return self.update(Message::Read(read));
                }
            }
            Message::Read(Ok(mut state)) => {
                for phone in &mut state.phones {
                    if phone.pair != Pair::Linked && self.given_up.as_ref() == Some(&phone.id) {
                        phone.pair = Pair::No;
                    }
                }
                // Linking ends once the phone said yes or no
                let mut phones = state.phones.iter();
                self.linking = phones
                    .find(|phone| phone.pair == Pair::Asked)
                    .map(|phone| phone.id.clone());
                // A phone just linked: its page, not the setup. None left:
                // the setup is the page itself
                let before = self
                    .state
                    .as_ref()
                    .map_or(0, |state| state.linked().count());
                let linked = state.linked().count();
                if linked > before || linked == 0 {
                    self.adding = false;
                }
                self.state = Some(state);
            }
            Message::Read(Err(error)) => {
                // Once, not every 2 s: the page then shows what it knew
                if self.state.is_none() && self.failed.is_none() {
                    self.state = Some(phone_link::State::default());
                    self.failed = Some(Failed::new(
                        crate::common::open_title("KDE Connect"),
                        failure::local(&error),
                        Message::Opened,
                    ));
                }
            }
            Message::Kind(i) => {
                self.kind = Some(if i == 0 { Kind::Android } else { Kind::Iphone });
            }
            Message::Add => {
                self.adding = true;
                self.kind = None;
            }
            Message::CloseSetup => self.adding = false,
            Message::Link(id) => {
                self.given_up = None;
                self.linking = Some(id.clone());
                return self.ask(tr("Link"), Message::Link(id.clone()), move || {
                    phone_link::link(&id)
                });
            }
            Message::Accept(id) => {
                return self.ask(tr("Link"), Message::Accept(id.clone()), move || {
                    phone_link::accept(&id)
                });
            }
            Message::Cancel(id) => {
                self.linking = None;
                self.given_up = Some(id.clone());
                // (shown as asked no more until the list is read again)
                if let Some(phone) = self
                    .state
                    .as_mut()
                    .and_then(|state| state.phones.iter_mut().find(|phone| phone.id == id))
                {
                    phone.pair = Pair::No;
                }
                return self.ask(tr("Cancel"), Message::Cancel(id.clone()), move || {
                    phone_link::cancel(&id)
                });
            }
            Message::Ring(id) => {
                return self.ask(tr("Ring"), Message::Ring(id.clone()), move || {
                    phone_link::ring(&id)
                });
            }
            Message::Unlink(id) => self.unlinking = Some(id),
            Message::KeepLinked => self.unlinking = None,
            Message::ConfirmUnlink(id) => {
                self.unlinking = None;
                return self.ask(
                    tr("Unlink"),
                    Message::ConfirmUnlink(id.clone()),
                    move || phone_link::unlink(&id),
                );
            }
            Message::Notifications(id, on) => {
                if let Some(phone) = self
                    .state
                    .as_mut()
                    .and_then(|state| state.phones.iter_mut().find(|phone| phone.id == id))
                {
                    phone.notifications = on;
                }
                return self.ask(
                    tr("Notifications of the phone"),
                    Message::Notifications(id.clone(), on),
                    move || phone_link::set_notifications(&id, on),
                );
            }
            Message::Photos(id) => {
                // Mounting the phone's files can take a few seconds
                return Task::perform(
                    async move {
                        let folder = {
                            let id = id.clone();
                            tokio::task::spawn_blocking(move || phone_link::photos(&id))
                                .await
                                .unwrap_or_else(|error| Err(error.to_string()))
                        };
                        (id, folder)
                    },
                    |(id, folder)| cosmic::Action::App(Message::PhotosFolder(id, folder)),
                );
            }
            Message::PhotosFolder(id, Ok(folder)) => {
                return self.launch(
                    "cosmic-files",
                    &[&folder.to_string_lossy()],
                    tr("Photos of the phone").to_owned(),
                    Message::Photos(id),
                );
            }
            Message::PhotosFolder(id, Err(error)) => {
                self.failed = Some(Failed::new(
                    tr("Photos of the phone"),
                    failure::local(&error),
                    Message::Photos(id),
                ));
            }
            Message::Send(id) => {
                use cosmic::dialog::file_chooser;
                let dialog =
                    file_chooser::open::Dialog::new().title(tr("Choose the files to send"));
                return Task::perform(
                    async move {
                        let files = dialog
                            .open_files()
                            .await
                            .map(|response| {
                                response
                                    .urls()
                                    .iter()
                                    .filter_map(|url| url.to_file_path().ok())
                                    .collect()
                            })
                            .unwrap_or_default();
                        (id, files)
                    },
                    |(id, files)| cosmic::Action::App(Message::Chosen(id, files)),
                );
            }
            Message::Chosen(_, files) if files.is_empty() => {}
            Message::Chosen(id, files) => {
                return self.ask(
                    tr("Send files to the phone"),
                    Message::Send(id.clone()),
                    move || phone_link::send(&id, &files),
                );
            }
            Message::Done(title, retry, result) => {
                // (the list is read again: what did not work shows as it was)
                self.asked += 1;
                if matches!(*retry, Message::Cancel(_)) {
                    self.given_up = None;
                }
                if let Err(error) = result {
                    self.failed = Some(Failed::new(title, failure::local(&error), *retry));
                }
            }
            Message::OpenKdeConnect => {
                return self.launch(
                    "kdeconnect-app",
                    &[],
                    tr("Open KDE Connect").to_owned(),
                    Message::OpenKdeConnect,
                );
            }
            Message::OpenLocalSend if localsend_installed() => {
                return self.launch(
                    "flatpak",
                    &["run", LOCALSEND],
                    tr("Open LocalSend").to_owned(),
                    Message::OpenLocalSend,
                );
            }
            // A first-boot app: removed since, COSMIC Store has it
            Message::OpenLocalSend => {
                return self.launch(
                    "cosmic-store",
                    &[],
                    crate::common::open_title("COSMIC Store"),
                    Message::OpenLocalSend,
                );
            }
            Message::OpenFiles => {
                return self.launch(
                    "cosmic-files",
                    &[],
                    tr("Open Files").to_owned(),
                    Message::OpenFiles,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
        }
        Task::none()
    }

    /// Back (Escape, Alt + Left): what a question's second button does, then
    /// out of "Another phone"
    pub fn back(&self) -> Back<Message> {
        if self.unlinking.is_some() {
            Back::Page(Message::KeepLinked)
        } else if let Some(id) = &self.linking {
            Back::Page(Message::Cancel(id.clone()))
        } else if let Some(phone) = self.asked_by() {
            Back::Page(Message::Cancel(phone.id.clone()))
        } else if self.adding {
            Back::Page(Message::CloseSetup)
        } else {
            Back::Leave
        }
    }

    /// The phone that asks to be linked
    fn asked_by(&self) -> Option<&phone_link::Phone> {
        let phones = &self.state.as_ref()?.phones;
        phones.iter().find(|phone| phone.pair == Pair::AskedByPhone)
    }

    /// The title of "Another phone" and the words under it, shown in place
    /// of the tool's own
    pub fn heading(&self) -> Option<(&'static str, &'static str)> {
        self.adding
            .then_some(("Another phone", "Another Android phone, or an iPhone."))
    }

    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(id) = &self.unlinking {
            let dialog = widget::dialog()
                .title(fill(tr("Unlink “{}”?"), &self.name(id)))
                .body(tr(
                    "It will no longer see this computer. You can link it again later.",
                ))
                .primary_action(
                    widget::button::destructive(tr("Unlink"))
                        .on_press(Message::ConfirmUnlink(id.clone())),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::KeepLinked),
                );
            return Some(dialog.into());
        }
        let state = self.state.as_ref()?;
        // Asked from here: the code to check on the phone
        if let Some(id) = &self.linking {
            let phone = state.phones.iter().find(|phone| phone.id == *id);
            let name = phone.map_or(id.as_str(), |phone| phone.name.as_str());
            let mut control = widget::column::with_capacity(2).spacing(theme::spacing().space_s);
            if let Some(phone) = phone.filter(|phone| !phone.code.is_empty()) {
                control = control.push(code(&phone.code));
            }
            let dialog = widget::dialog()
                .title(fill(tr("Link “{}”"), name))
                .body(tr("Accept on the phone. It shows the same code:"))
                .control(control.push(dim_caption(tr(
                    "Not the same code? Press Cancel: it is another phone.",
                ))))
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::Cancel(id.clone())),
                );
            return Some(dialog.into());
        }
        let phone = self.asked_by()?;
        let dialog = widget::dialog()
            .title(fill(tr("“{}” asks to be linked"), &phone.name))
            .body(tr("Link only if the phone shows the same code:"))
            .control(code(&phone.code))
            .primary_action(
                widget::button::suggested(tr("Link")).on_press(Message::Accept(phone.id.clone())),
            )
            .secondary_action(
                widget::button::standard(tr("Refuse")).on_press(Message::Cancel(phone.id.clone())),
            );
        Some(dialog.into())
    }

    pub fn view(&self) -> Element<'_, Message> {
        if self.off {
            return off_view();
        }
        let linked: Vec<&phone_link::Phone> =
            self.state.iter().flat_map(|state| state.linked()).collect();
        if linked.is_empty() || self.adding {
            self.setup()
        } else {
            self.linked_view(&linked)
        }
    }

    /// No phone yet: which kind, then how to link it (Android) or to send
    /// with LocalSend (iPhone), and the cable
    fn setup(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let picked = self.kind.map(|kind| usize::from(kind == Kind::Iphone));
        let kind = widget::settings::section().add(
            widget::settings::item_row(vec![
                common::state_icon("smartphone-symbolic", false),
                style::row_title(tr("Which phone?"))
                    .width(Length::Fill)
                    .into(),
                // (names of their own: never translated)
                style::choices_maybe(&["Android", "iPhone"], picked, Message::Kind),
            ])
            .spacing(space_s),
        );
        let mut page = widget::column::with_capacity(4).spacing(space_s).push(kind);
        match self.kind {
            None => {
                page = page.push(cable_row("Unlock it and allow access."));
            }
            Some(Kind::Android) => {
                let computer = self
                    .state
                    .as_ref()
                    .map_or("", |state| state.computer.as_str());
                let steps = widget::settings::section()
                    .add(step(
                        1,
                        "Install KDE Connect on the phone",
                        tr("Scan this code with its camera: Google Play opens. KDE Connect is free.").to_owned(),
                        Some(qr(KDECONNECT_QR)),
                    ))
                    .add(step(
                        2,
                        "Open it, on the same Wi-Fi",
                        fill(tr("On the phone, this computer is called “{}”."), computer),
                        None,
                    ))
                    .add(step(
                        3,
                        "Link it here",
                        tr("Press Link next to your phone, then check the code.").to_owned(),
                        None,
                    ));
                page = page
                    .push(heading(tr("Link it once"), steps))
                    .push(heading(tr("Phones nearby"), self.nearby()));
            }
            Some(Kind::Iphone) => {
                let steps = widget::settings::section()
                    .add(step(
                        1,
                        "Install LocalSend on the iPhone",
                        tr("Scan this code with its camera. LocalSend is free.").to_owned(),
                        Some(qr(LOCALSEND_QR)),
                    ))
                    .add(step(
                        2,
                        "Open LocalSend here and on the iPhone",
                        tr("On the same Wi-Fi.").to_owned(),
                        Some(
                            widget::button::suggested(tr("Open LocalSend"))
                                .on_press(Message::OpenLocalSend)
                                .into(),
                        ),
                    ))
                    .add(step(
                        3,
                        "Send",
                        tr("On the iPhone, pick the photos, then this computer: they arrive in Downloads. It works the other way too.").to_owned(),
                        None,
                    ));
                page = page
                    .push(heading(tr("Photos and files over Wi-Fi"), steps))
                    .push(cable_row(
                        "Unlock the iPhone and press Trust: its photos show in Files.",
                    ))
                    .push(
                        dim_caption(tr(
                            "An iPhone keeps its notifications to itself: they cannot show here.",
                        ))
                        .wrapping(Wrapping::Word),
                    );
            }
        }
        page.into()
    }

    /// The phones KDE Connect sees and that are not linked yet
    fn nearby(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let nearby: Vec<&phone_link::Phone> = self
            .state
            .iter()
            .flat_map(|state| &state.phones)
            .filter(|phone| phone.reachable && phone.pair != Pair::Linked)
            .collect();
        if nearby.is_empty() {
            return widget::settings::section()
                .add(
                    widget::settings::item_row(vec![
                        widget::progress_bar::indeterminate_circular()
                            .size(20.0)
                            .apply(widget::container)
                            .center(Length::Fixed(24.0))
                            .into(),
                        common::label(
                            tr("Looking for phones on your Wi-Fi…"),
                            tr("KDE Connect must be open on the phone.").to_owned(),
                        ),
                    ])
                    .spacing(space_s),
                )
                .into();
        }
        nearby
            .into_iter()
            .fold(widget::settings::section(), |section, phone| {
                section.add(
                    widget::settings::item_row(vec![
                        common::state_icon("smartphone-symbolic", false),
                        common::two_lines(
                            style::row_title(phone.name.clone()).into(),
                            tr("Found on your Wi-Fi.").to_owned(),
                        ),
                        widget::button::suggested(tr("Link…"))
                            .on_press_maybe(
                                self.linking
                                    .is_none()
                                    .then(|| Message::Link(phone.id.clone())),
                            )
                            .into(),
                    ])
                    .spacing(space_s),
                )
            })
            .into()
    }

    /// The linked phones: where each is, what goes between them, then
    /// another phone and KDE Connect's own window
    fn linked_view<'a>(&'a self, linked: &[&'a phone_link::Phone]) -> Element<'a, Message> {
        let space_s = theme::spacing().space_s;
        let mut page = widget::column::with_capacity(2 * linked.len() + 1).spacing(space_s);
        for phone in linked {
            page = page.push(phone_section(phone)).push(between(phone));
        }
        let more = widget::settings::section()
            .add(row(
                "list-add-symbolic",
                "Another phone",
                "Another Android phone, or an iPhone.",
                widget::button::standard(tr("Add…"))
                    .on_press(Message::Add)
                    .into(),
            ))
            .add(row(
                "emblem-system-symbolic",
                "More options",
                "Remote control, commands and more, in KDE Connect.",
                widget::button::standard(tr("Open KDE Connect"))
                    .on_press(Message::OpenKdeConnect)
                    .into(),
            ));
        page.push(more).into()
    }
}

/// A linked phone: connected or not, its battery, ring it, unlink it
fn phone_section(phone: &phone_link::Phone) -> Element<'_, Message> {
    let space_s = theme::spacing().space_s;
    let state = match (phone.reachable, phone.battery) {
        (true, Some(level)) => fill(tr("Connected. Battery {}%."), &level.to_string()),
        (true, None) => tr("Found on your Wi-Fi.").to_owned(),
        (false, _) => tr("Away, or its Wi-Fi is off. It comes back by itself.").to_owned(),
    };
    let buttons = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .push(
            widget::button::standard(tr("Ring"))
                .on_press_maybe(phone.reachable.then(|| Message::Ring(phone.id.clone()))),
        )
        .push(widget::button::standard(tr("Unlink…")).on_press(Message::Unlink(phone.id.clone())));
    widget::settings::section()
        .add(
            widget::settings::item_row(vec![
                common::state_icon("smartphone-symbolic", phone.reachable),
                common::two_lines(style::row_title(phone.name.clone()).into(), state),
                buttons.into(),
            ])
            .spacing(space_s),
        )
        .into()
}

/// Photos, files and notifications of a linked phone (only while it is
/// there, but the notifications' switch)
fn between(phone: &phone_link::Phone) -> Element<'_, Message> {
    let on = phone.reachable;
    widget::settings::section()
        .add(row(
            "folder-pictures-symbolic",
            "Photos of the phone",
            "Its camera folder opens in Files: copy the ones you want.",
            widget::button::standard(tr("Open"))
                .on_press_maybe(on.then(|| Message::Photos(phone.id.clone())))
                .into(),
        ))
        .add(row(
            "document-send-symbolic",
            "Send files to the phone",
            "They arrive in its Downloads. From the phone: Share, then KDE Connect.",
            widget::button::standard(tr("Send…"))
                .on_press_maybe(on.then(|| Message::Send(phone.id.clone())))
                .into(),
        ))
        .add(style::switch_row(
            row(
                "notification-symbolic",
                "Notifications of the phone",
                "Messages and calls show here, and you can answer messages.",
                widget::toggler(phone.notifications)
                    .on_toggle({
                        let id = phone.id.clone();
                        move |on| Message::Notifications(id.clone(), on)
                    })
                    .into(),
            ),
            tr("Notifications of the phone"),
            Some(Message::Notifications(
                phone.id.clone(),
                !phone.notifications,
            )),
        ))
        .into()
}

/// A parent turned it off for this child: the cable still works
fn off_view<'a>() -> Element<'a, Message> {
    let space_s = theme::spacing().space_s;
    widget::column::with_capacity(2)
        .spacing(space_s)
        .push(
            widget::settings::section().add(
                widget::settings::item_row(vec![
                    common::state_icon("smartphone-symbolic", false),
                    common::label(
                        tr("Linking a phone is off"),
                        tr("A parent turned it off for this account. Photos can still come by cable.").to_owned(),
                    ),
                ])
                .spacing(space_s),
            ),
        )
        .push(cable_row(
            "Unlock it and allow access.",
        ))
        .into()
}

fn cable_row<'a>(caption: &'static str) -> Element<'a, Message> {
    widget::settings::section()
        .add(row(
            "usb-symbolic",
            "With a cable",
            caption,
            widget::button::standard(tr("Open Files"))
                .on_press(Message::OpenFiles)
                .into(),
        ))
        .into()
}

/// The code both screens show, as two groups of four ("8F3A 21C7")
fn code<'a>(key: &str) -> Element<'a, Message> {
    text::title2(grouped(key))
        .font(cosmic::font::mono())
        .apply(widget::container)
        .center_x(Length::Fill)
        .into()
}

fn grouped(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    chars
        .chunks(4)
        .map(|group| group.iter().collect::<String>())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A heading over its section, as "How it works"
fn heading<'a>(title: &'a str, section: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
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

fn row<'a>(
    icon: &'static str,
    title: &'static str,
    caption: &'static str,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    widget::settings::item_row(vec![
        common::state_icon(icon, false),
        common::label(tr(title), tr(caption).to_owned()),
        control,
    ])
    .spacing(theme::spacing().space_s)
    .into()
}

/// A numbered step, with what it needs on its right (a code to scan, a
/// button)
fn step<'a>(
    n: usize,
    title: &'static str,
    caption: String,
    control: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let mut items = vec![
        crate::tool_steps::number(n),
        common::label(tr(title), caption),
    ];
    items.extend(control);
    widget::settings::item_row(items)
        .spacing(theme::spacing().space_s)
        .into()
}

fn qr<'a>(path: &'static str) -> Element<'a, Message> {
    widget::svg(widget::svg::Handle::from_path(path))
        .width(96)
        .height(96)
        .into()
}

/// A child whose parent turned linking a phone off (Parental controls)
fn turned_off() -> bool {
    std::env::var("USER")
        .ok()
        .and_then(|user| sterenn_apps::parental_rules::Rules::load(&user))
        .is_some_and(|rules| !rules.phone)
}

fn localsend_installed() -> bool {
    let user = crate::system::xdg("XDG_DATA_HOME", ".local/share")
        .join("flatpak/app")
        .join(LOCALSEND);
    std::path::Path::new("/var/lib/flatpak/app")
        .join(LOCALSEND)
        .exists()
        || user.exists()
}

/// A phone linked and there, for the image's screenshots
/// (STERENN_TOOLS_PREVIEW=phone)
/// The phones as KDE Connect knows them (after asking those that are on
/// to answer again, when look_again)
fn read(look_again: bool) -> Result<phone_link::State, String> {
    if crate::common::preview("phone") {
        return Ok(preview());
    }
    if look_again {
        phone_link::look_again()?;
    }
    phone_link::read()
}

fn preview() -> phone_link::State {
    phone_link::State {
        computer: "sterenn".to_owned(),
        phones: vec![phone_link::Phone {
            id: "preview".to_owned(),
            name: "Pixel 8".to_owned(),
            reachable: true,
            pair: Pair::Linked,
            code: String::new(),
            battery: Some(76),
            notifications: true,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list read before the phone was told no still says it asks: the
    /// question does not come back with it, only once the phone knows
    #[test]
    fn a_link_given_up_does_not_come_back() {
        let read = |pair| {
            Message::Read(Ok(phone_link::State {
                phones: vec![phone_link::Phone {
                    id: "tab".to_owned(),
                    name: "Tab".to_owned(),
                    reachable: true,
                    pair,
                    code: String::new(),
                    battery: None,
                    notifications: false,
                }],
                ..phone_link::State::default()
            }))
        };
        for asked in [Pair::Asked, Pair::AskedByPhone] {
            let mut page = Page::new();
            let _ = page.update(read(asked));
            for told in [Ok(()), Err("KDE Connect is not there".to_owned())] {
                let cancel = Message::Cancel("tab".to_owned());
                assert!(page.dialog().is_some());
                let _ = page.update(cancel.clone());
                for _ in 0..2 {
                    assert!(page.dialog().is_none());
                    let _ = page.update(read(asked));
                }
                // Told, or not: read again, the phone may still ask
                let (failed, before) = (told.is_err(), page.asked);
                let _ = page.update(Message::Done(String::new(), Box::new(cancel), told));
                assert_eq!(page.take_failed().is_some(), failed);
                assert_eq!(page.asked, before + 1);
                let Message::Read(first) = read(asked) else {
                    unreachable!("a list read");
                };
                let _ = page.update(Message::ReadFirst(before, first));
                assert!(page.dialog().is_none());
                let _ = page.update(read(asked));
            }
        }
    }

    #[test]
    fn shows_the_code_in_two_groups() {
        assert_eq!(grouped("8F3A21C7"), "8F3A 21C7");
        assert_eq!(grouped("8F3A"), "8F3A");
        assert_eq!(grouped(""), "");
    }
}
