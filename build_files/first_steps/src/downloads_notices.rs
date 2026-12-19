//! The Notifications page: when Downloads tells about a file. What needs
//! the person is told whatever they pick (downloads_notify.rs).

use crate::downloads_panels::explains;
use crate::downloads_view::{caption, frame};
use crate::{App, Message};
use cosmic::iced::Length;
use cosmic::widget::{self, settings};
use cosmic::{Element, theme};
use sterenn_apps::downloads_list::Notices;
use sterenn_apps::i18n::tr;
use sterenn_apps::style;

pub const TEXTS: &[&str] = &[
    "Notifications",
    "What Downloads tells you, and when.",
    "When to tell you",
    "Start and arrival",
    "Arrival only",
    "Only when needed",
    "When Downloads takes a file from the browser, then when it has arrived.",
    "When a file has arrived. A click opens it.",
    "Only when a download needs you.",
    "No bursts",
    "Several files at once give one notification, updated in place. A file’s arrival takes the place of its start.",
    "Always told",
    "An expired link or a full disk: Downloads tells you whatever you pick here.",
];

/// Each choice: its name, then what it tells
const CHOICES: [(&str, &str); 3] = [
    (
        "Start and arrival",
        "When Downloads takes a file from the browser, then when it has arrived.",
    ),
    ("Arrival only", "When a file has arrived. A click opens it."),
    ("Only when needed", "Only when a download needs you."),
];

pub fn page(app: &App) -> Element<'_, Message> {
    let notices = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings.notices)
        .unwrap_or_default();
    let picked = Notices::ALL
        .iter()
        .position(|each| *each == notices)
        .unwrap_or(0);
    let names = CHOICES.map(|(name, _)| tr(name));
    let choose = widget::column::with_capacity(3)
        .spacing(theme::spacing().space_xs)
        .push(style::row_title(tr("When to tell you")))
        .push(style::choices(&names, picked, |at| {
            Message::Notices(Notices::ALL[at])
        }))
        .push(style::one_of(
            CHOICES
                .iter()
                .map(|(_, about)| caption(tr(about)))
                .collect(),
            picked,
        ))
        .width(Length::Fill);
    let section = settings::section()
        .add(settings::item_row(vec![choose.into()]))
        .add(explains(
            "view-paged-symbolic",
            "No bursts",
            "Several files at once give one notification, updated in place. A file’s arrival takes the place of its start.",
        ))
        .add(explains(
            "dialog-warning-symbolic",
            "Always told",
            "An expired link or a full disk: Downloads tells you whatever you pick here.",
        ));
    frame(
        "notification-symbolic",
        tr("Notifications").to_owned(),
        tr("What Downloads tells you, and when.").to_owned(),
        None,
        section.into(),
    )
}
