//! The Notifications page: when Downloads tells about a file. What needs
//! the person is told whatever they pick (downloads_notify.rs).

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
    "When a browser hands over a file, and when it arrives.",
    "When a file arrives.",
    "Only for an expired link or a full disk.",
];

/// Each choice: its name, then what it tells
const CHOICES: [(&str, &str); 3] = [
    (
        "Start and arrival",
        "When a browser hands over a file, and when it arrives.",
    ),
    ("Arrival only", "When a file arrives."),
    (
        "Only when needed",
        "Only for an expired link or a full disk.",
    ),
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
    let section = settings::section().add(settings::item_row(vec![choose.into()]));
    frame(
        "notification-symbolic",
        tr("Notifications").to_owned(),
        tr("What Downloads tells you, and when.").to_owned(),
        None,
        section.into(),
    )
}
