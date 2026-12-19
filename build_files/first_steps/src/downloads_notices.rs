//! The Notifications page: whether Downloads tells when a browser hands a
//! file over and when a file arrives. What needs the person is told
//! whatever they pick (downloads_notify.rs).

use crate::downloads_panels::switch;
use crate::downloads_view::frame;
use crate::{App, Message};
use cosmic::Element;
use cosmic::widget::settings;
use sterenn_apps::i18n::tr;

pub const TEXTS: &[&str] = &[
    "Notifications",
    "What Downloads tells you, and when.",
    "When to tell you",
    "When a browser hands over a file",
    "When a file arrives",
];

pub fn page(app: &App) -> Element<'_, Message> {
    let settings = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings)
        .unwrap_or_default();
    let section = settings::section()
        .title(tr("When to tell you"))
        .add(switch(
            "When a browser hands over a file",
            settings.tell_start,
            None,
            Message::TellStart,
        ))
        .add(switch(
            "When a file arrives",
            settings.tell_arrival,
            None,
            Message::TellArrival,
        ));
    frame(
        "notification-symbolic",
        tr("Notifications").to_owned(),
        tr("What Downloads tells you, and when.").to_owned(),
        None,
        section.into(),
    )
}
