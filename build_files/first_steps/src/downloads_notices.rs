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
    "When Downloads lets you know.",
    "When a download starts",
    "When a download finishes",
];

pub fn page(app: &App) -> Element<'_, Message> {
    let settings = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings)
        .unwrap_or_default();
    let section = settings::section()
        .add(switch(
            "When a download starts",
            settings.tell_start,
            None,
            Message::TellStart,
        ))
        .add(switch(
            "When a download finishes",
            settings.tell_arrival,
            None,
            Message::TellArrival,
        ));
    frame(
        "notification-symbolic",
        tr("Notifications").to_owned(),
        tr("When Downloads lets you know.").to_owned(),
        None,
        section.into(),
    )
}
