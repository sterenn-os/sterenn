// What the tools of Sterenn OS Tools share (tools.rs): their toasts, their
// round symbol, the rows' text and symbols, and running a command in the
// background.

use cosmic::iced::Length;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget;
use cosmic::{Apply, Element, theme};

/// A short message a page asks the window to show at the bottom (tools.rs
/// keeps one toaster for every page, so that pages made of several parts
/// show their messages the same way): its text, and maybe a button, with
/// its label and the page's message it sends
#[derive(Clone, Debug)]
pub struct ToastAsk<M> {
    pub text: String,
    pub action: Option<(String, Box<M>)>,
}

/// Asks the window for a toast; `wrap` is the page's message that carries it
pub fn toast<M: Send + 'static>(
    text: String,
    action: Option<(String, M)>,
    wrap: fn(ToastAsk<M>) -> M,
) -> cosmic::app::Task<M> {
    let action = action.map(|(label, message)| (label, Box::new(message)));
    cosmic::app::Task::done(cosmic::Action::App(wrap(ToastAsk { text, action })))
}

/// What a tool's tile on the toolbox says (tools.rs): nothing known yet
/// (its usual caption), not shown (nothing to do on this computer), how
/// things are, or something that needs attention. Pending: nothing at all
/// yet (an empty line), while the toolbox reads it for the first time on
/// this computer (the toolbox keeps what its tiles say, overview.rs)
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Summary {
    Unknown,
    Hidden,
    Says(String),
    Warns(String),
    Pending,
}

/// What Escape, Alt + Left or the mouse's back button does on a tool's page
/// (tools_view.rs): something of the page first (a question taken back, a
/// field closed, a list of apps closed), nothing while a change runs in a
/// dialog, else back to the toolbox
#[derive(Clone, Debug)]
pub enum Back<M> {
    Page(M),
    Wait,
    Leave,
}

impl<M> Back<M> {
    /// The page's message wrapped in the window's
    pub fn map<N>(self, wrap: impl FnOnce(M) -> N) -> Back<N> {
        match self {
            Back::Page(message) => Back::Page(wrap(message)),
            Back::Wait => Back::Wait,
            Back::Leave => Back::Leave,
        }
    }
}

/// A tool's symbol in a round accent-colored button shape, as the dock's
/// icons of Sterenn OS: on the toolbox's tiles and at the top of a tool
pub fn tool_icon<'a, M: 'static>(name: &'static str, size: u16) -> Element<'a, M> {
    symbol(name, size / 2)
        .apply(widget::container)
        .center(Length::Fixed(f32::from(size)))
        .class(theme::Container::custom(move |theme| {
            let accent = theme.cosmic().accent_color();
            cosmic::iced::widget::container::Style {
                icon_color: Some(cosmic::iced::Color::WHITE),
                background: Some(cosmic::iced::Background::Color(accent.into())),
                border: cosmic::iced::Border {
                    radius: (f32::from(size) / 2.0).into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }))
        .into()
}

pub use crate::i18n::fill;

/// The symbol in front of a row: in the accent color when it stands out
pub fn state_icon<'a, M: 'static>(name: &'static str, accent: bool) -> Element<'a, M> {
    let icon = symbol(name, 24).apply(widget::container);
    if accent {
        icon.class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().accent_color().into()),
                ..Default::default()
            }
        }))
        .into()
    } else {
        icon.into()
    }
}

/// A control that asks for an administrator's password: a padlock in
/// front of it on an account that is not one (the tool's header says whose
/// password, tools_view.rs); the control alone for an administrator
pub fn admin_only<'a, M: 'static>(control: Element<'a, M>) -> Element<'a, M> {
    if crate::system::is_admin() {
        return control;
    }
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(cosmic::iced::Alignment::Center)
        .push(symbol("changes-prevent-symbolic", 16))
        .push(control)
        .into()
}

/// Where things stand, in front of a tool's first row: all well, something
/// to do, or nothing to judge (the row's own symbol)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    Good,
    Warns,
    Plain(&'static str),
}

/// The symbol of a row that says where things stand: a green tick, the
/// warning sign in the warning color, or the row's own symbol
pub fn standing_icon<'a, M: 'static>(standing: Standing) -> Element<'a, M> {
    let (name, warns) = match standing {
        Standing::Good => ("emblem-default-symbolic", false),
        Standing::Warns => ("dialog-warning-symbolic", true),
        Standing::Plain(name) => return state_icon(name, false),
    };
    symbol(name, 24)
        .apply(widget::container)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            cosmic::iced::widget::container::Style {
                icon_color: Some(
                    if warns {
                        cosmic.warning_color()
                    } else {
                        cosmic.success_color()
                    }
                    .into(),
                ),
                ..Default::default()
            }
        }))
        .into()
}

pub use crate::style::{
    dim_caption, row_title, switch_row, symbol, symbol_handle, with_field_error,
};

/// A row's text: a first line (usually its title, `row_title`), and a
/// dimmed caption under it
pub fn two_lines<'a, M: 'static>(first: Element<'a, M>, caption: String) -> Element<'a, M> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(first)
        .push(dim_caption(caption).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// A row with its title and caption only (no first-line widget)
pub fn label<'a, M: 'static>(title: &'static str, caption: String) -> Element<'a, M> {
    two_lines(row_title(title).into(), caption)
}

/// What the image's screenshot test asks a page to show at once, from
/// STERENN_TOOLS_PREVIEW (tests/vm-lib.sh): "failure" (a failure card in
/// Free up space), "developer-tools" or "games" (that list open in Install
/// apps) or
/// "offline" (Web apps without fetching its sites' icons)
pub fn preview(what: &str) -> bool {
    std::env::var("STERENN_TOOLS_PREVIEW").is_ok_and(|value| value == what)
}

/// A page of the Sterenn OS site in the session language ("docs/updates/")
pub fn site_url(path: &str) -> String {
    format!(
        "https://sterenn-os.github.io/sterenn/{}{path}",
        crate::i18n::site_folder()
    )
}

/// What a card calls a button that opens an app or a folder, when it did
/// not open: "Open Backups"
pub fn open_title(what: &str) -> String {
    fill(crate::i18n::tr("Open {}"), what)
}

pub use crate::process::spawn;

/// Reads something again in the background, for a page that already shows
/// what it knew (`known`): the page hears back only when it changed. Each
/// message draws the whole window again, which takes a moment in a virtual
/// machine without 3D acceleration, so nothing is sent for nothing.
pub fn read_if_changed<T, M>(
    known: T,
    read: impl FnOnce() -> T + Send + 'static,
    message: fn(T) -> M,
) -> cosmic::app::Task<M>
where
    T: PartialEq + Send + 'static,
    M: Send + 'static,
{
    cosmic::iced::Task::future(async move {
        let now = tokio::task::spawn_blocking(read).await.ok()?;
        (now != known).then(|| cosmic::Action::App(message(now)))
    })
    .and_then(cosmic::iced::Task::done)
}
