// Sterenn's own apps, at the end of Install apps: Tonight's sky and Capsule
// of the day, each with a switch in a dialog. Switched off, the app leaves
// this person's apps and says nothing at sign-in (own_apps.rs); its
// notebook or album stays. A child's list of apps is the parents' to
// choose, in Parental controls: the row is not on a child's page.

use super::{Message, Page};
use crate::common::{label, switch_row};
use crate::failure::{Failed, local};
use crate::i18n::tr;
use crate::own_apps::{self, OwnApp};
use cosmic::widget::{self, settings};
use cosmic::{Element, theme};

pub const TEXTS: &[&str] = &[
    "Sterenn’s own apps",
    "Tonight’s sky and Capsule of the day: keep them or put them away.",
    "Switched off, an app leaves your apps and tells you nothing when you log in. Your notebook and your album are kept.",
    "Tonight’s sky",
    "The sky above your town, and what to see tonight.",
    "Capsule of the day",
    "own|A picture of space each day you log in.",
];

/// Each app's disc (its window's own symbol), name and line
const APPS: [(OwnApp, &str, &str, &str); 2] = [
    (
        own_apps::SKY,
        "weather-clear-night-symbolic",
        "Tonight’s sky",
        "The sky above your town, and what to see tonight.",
    ),
    (
        own_apps::CAPSULE,
        "camera-photo-symbolic",
        "Capsule of the day",
        "own|A picture of space each day you log in.",
    ),
];

#[derive(Clone, Debug)]
pub enum OwnMessage {
    Open,
    /// An app kept (true) or put away
    Keep(OwnApp, bool),
    Close,
}

/// The dialog while it is open: whether each app is kept, read when it opens
#[derive(Default)]
pub struct OwnView {
    kept: Option<[bool; 2]>,
}

impl OwnView {
    pub fn is_open(&self) -> bool {
        self.kept.is_some()
    }
}

impl Page {
    pub(super) fn own_update(&mut self, message: OwnMessage) {
        match message {
            OwnMessage::Open => {
                self.own.kept = Some(APPS.map(|(app, ..)| !own_apps::is_away(app)));
            }
            OwnMessage::Keep(app, keep) => {
                if let Err(error) = own_apps::set_away(app, !keep) {
                    let title = APPS
                        .iter()
                        .find(|entry| entry.0 == app)
                        .map(|entry| entry.2);
                    self.failed = Some(Failed::new(
                        tr(title.unwrap_or("Sterenn’s own apps")),
                        local(&error),
                        Message::Own(OwnMessage::Keep(app, keep)),
                    ));
                }
                self.own.kept = Some(APPS.map(|(app, ..)| !own_apps::is_away(app)));
            }
            OwnMessage::Close => self.own.kept = None,
        }
    }

    pub(super) fn own_dialog(&self) -> Option<Element<'_, Message>> {
        let kept = self.own.kept?;
        let space_s = theme::spacing().space_s;
        let section = APPS.iter().zip(kept).fold(
            settings::section(),
            |section, (&(app, symbol, title, line), on)| {
                section.add(switch_row(
                    settings::item_row(vec![
                        crate::style::icon_disc(symbol, 32),
                        label(tr(title), tr(line).to_owned()),
                        widget::toggler(on)
                            .on_toggle(move |on| Message::Own(OwnMessage::Keep(app, on)))
                            .into(),
                    ])
                    .spacing(space_s),
                    tr(title),
                    Some(Message::Own(OwnMessage::Keep(app, !on))),
                ))
            },
        );
        Some(
            widget::dialog()
                .title(tr("Sterenn’s own apps"))
                .body(tr("Switched off, an app leaves your apps and tells you nothing when you log in. Your notebook and your album are kept."))
                .control(section)
                .primary_action(
                    widget::button::suggested(tr("Close"))
                        .on_press(Message::Own(OwnMessage::Close)),
                )
                .into(),
        )
    }
}
