// Control Center, Your picture: the account's picture, on the login and
// lock screens and at the top of this window. Sterenn OS's avatars, as in
// the first steps tour (the one picked is used at once, through
// AccountsService: system::set_avatar), or a photo of one's own in COSMIC
// Settings, which asks for a file.

use super::*;
use std::path::PathBuf;

pub const TEXTS: &[&str] = &[
    "A photo of your own",
    "In Settings, click your picture, then pick a file.",
    "Open",
];

/// The header's picture, drawn at twice its size for sharp edges on a
/// scaled display
const HEADER: u32 = 128;

#[derive(Clone, Debug)]
pub enum Message {
    /// The avatars cut round, the account's picture and the one in use
    /// among them (read in the background)
    Read(Read),
    Pick(usize),
    /// How setting the picture went (the one in use before, to show again
    /// when it did not work)
    Done(Option<PathBuf>, usize, Result<(), String>),
    /// COSMIC Settings' Users page, for a photo of one's own
    OpenSettings,
    Failed(Box<Failed<Message>>),
}

#[derive(Clone, Debug)]
pub struct Read {
    pictures: Vec<style::Picture>,
    header: Option<widget::image::Handle>,
    chosen: Option<PathBuf>,
}

pub struct Page {
    /// Empty places until the pictures are read: nothing moves when they
    /// come
    pictures: Vec<style::Picture>,
    read: bool,
    header: Option<widget::image::Handle>,
    chosen: Option<PathBuf>,
    /// The picture just set, for the header bar (tools_account.rs)
    changed: Option<PathBuf>,
    failed: Option<Failed<Message>>,
}

/// The pictures, the header's and the one in use: about 10 ms a picture
fn read() -> Read {
    let chosen = system::current_avatar();
    let login = std::env::var("USER").unwrap_or_default();
    let header = chosen
        .clone()
        .or_else(|| Some(tools_account::picture_file(&login)))
        .and_then(|path| style::round_picture(&path, HEADER));
    Read {
        pictures: style::round_pictures(system::avatars()),
        header,
        chosen,
    }
}

impl Page {
    pub fn new() -> Self {
        Page {
            pictures: style::waiting_pictures(&system::avatars()),
            read: false,
            header: None,
            chosen: None,
            changed: None,
            failed: None,
        }
    }

    /// The tool opened: what is in use is read again (it may have changed
    /// in Settings meanwhile)
    pub fn opened(&mut self) -> Task<Message> {
        Task::perform(
            async {
                tokio::task::spawn_blocking(read)
                    .await
                    .unwrap_or_else(|_| Read {
                        pictures: Vec::new(),
                        header: None,
                        chosen: None,
                    })
            },
            |read| cosmic::Action::App(Message::Read(read)),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Read(read) => {
                if !read.pictures.is_empty() {
                    self.pictures = read.pictures;
                }
                self.read = true;
                self.header = read.header;
                self.chosen = read.chosen;
            }
            Message::Pick(i) => {
                let Some(picture) = self.pictures.get(i) else {
                    return Task::none();
                };
                let path = picture.path.clone();
                // Shown as chosen at once: the accounts service takes a
                // moment
                let before = self.chosen.replace(path.clone());
                self.header = style::round_picture(&path, HEADER).or(Some(picture.small.clone()));
                return Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || system::set_avatar(&path))
                            .await
                            .unwrap_or_else(|error| Err(error.to_string()))
                    },
                    move |done| cosmic::Action::App(Message::Done(before, i, done)),
                );
            }
            Message::Done(_, i, Ok(())) => {
                if let Some(picture) = self.pictures.get(i) {
                    self.changed = Some(picture.path.clone());
                }
            }
            Message::Done(before, i, Err(error)) => {
                let tried = self.pictures.get(i).map(|picture| picture.path.clone());
                if self.chosen == tried {
                    self.header = before
                        .as_deref()
                        .and_then(|path| style::round_picture(path, HEADER));
                    self.chosen = before;
                }
                self.failed = Some(Failed::new(
                    tr("Your picture"),
                    failure::local(&error),
                    Message::Pick(i),
                ));
            }
            Message::OpenSettings => {
                return failure::launch(
                    "cosmic-settings",
                    &["users"],
                    common::open_title(tr("Settings")),
                    Message::OpenSettings,
                    Message::Failed,
                );
            }
            Message::Failed(failed) => self.failed = Some(*failed),
        }
        Task::none()
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// The picture just set, once, for the header bar
    pub fn take_changed(&mut self) -> Option<PathBuf> {
        self.changed.take()
    }

    /// The page header's picture: the account's own, once read (until
    /// then, the tool's symbol)
    pub fn header_picture(&self) -> Option<widget::image::Handle> {
        self.header.clone()
    }

    /// Sterenn OS's avatars in two rows, the one in use ringed, then a
    /// photo of one's own in Settings
    pub fn view(&self) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let pictures = self
            .pictures
            .iter()
            .enumerate()
            .map(|(i, picture)| {
                let button = style::picture_button(
                    picture.small.clone(),
                    style::PICTURE,
                    self.read && self.chosen.as_ref() == Some(&picture.path),
                    // For screen readers: "Your picture: rocket"
                    format!(
                        "{}: {}",
                        tr("Your picture"),
                        style::image_name(&picture.path)
                    ),
                    Message::Pick(i),
                );
                (button, picture.big.clone())
            })
            .collect();
        // The room of the two rows while they are read
        let rows = if self.pictures.is_empty() && !self.read {
            widget::container(widget::progress_bar::indeterminate_circular().size(48.0))
                .center_y(2 * style::PICTURE + style::PICTURE_GAP)
                .into()
        } else {
            style::picture_rows(pictures, style::PICTURE_GAP)
        };
        let grid = widget::container(rows)
            .center_x(Length::Fill)
            .padding([space_s, 0]);
        let own = widget::settings::item_row(vec![
            common::state_icon("camera-photo-symbolic", false),
            common::label(
                tr("A photo of your own"),
                tr("In Settings, click your picture, then pick a file.").to_owned(),
            ),
            widget::button::standard(tr("Open"))
                .on_press(Message::OpenSettings)
                .into(),
        ])
        .spacing(space_s);
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(widget::settings::section().add(grid))
            .push(widget::settings::section().add(own))
            .into()
    }
}
