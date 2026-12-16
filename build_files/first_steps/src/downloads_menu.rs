// A line's menu (its entries change with where the line stands), and
// whether the window can act on a browser's own download.

use crate::downloads_client::Line;
use crate::{Act, App, Message};
use cosmic::iced::{Length, Point};
use cosmic::widget::{self, text};
use cosmic::{Element, theme};
use sterenn_apps::downloads_list::{Item, State};
use sterenn_apps::i18n::tr;

const MENU_WIDTH: f32 = 250.0;

/// A line's menu: the symbol, and the menu open under it
pub(crate) fn more<'a>(app: &App, line: &Line) -> Element<'a, Message> {
    let id = line.item.id;
    let open = app.menu == Some(id);
    let button: Element<'a, Message> =
        widget::button::icon(widget::icon::from_name("view-more-symbolic"))
            .name(tr("More actions"))
            .tooltip(tr("More actions"))
            .on_press(Message::Menu(if open { None } else { Some(id) }))
            .into();
    if !open {
        return button;
    }
    let entries = menu_entries(app, line);
    let mut list = widget::column::with_capacity(entries.len());
    for entry in entries {
        list = match entry {
            None => {
                list.push(widget::container(widget::divider::horizontal::light()).padding([4, 12]))
            }
            Some((label, message)) => list.push(
                widget::button::custom(text::body(tr(label)))
                    .class(theme::Button::MenuItem)
                    .padding([8, 16])
                    .width(Length::Fill)
                    .on_press(message),
            ),
        };
    }
    widget::popover(button)
        .popup(
            widget::container(list)
                .padding([8, 0])
                .width(MENU_WIDTH)
                .class(theme::Container::Dropdown),
        )
        .on_close(Message::Menu(None))
        // Right edges aligned, just under the 32 px button (above it near
        // the window's foot)
        .position(widget::popover::Position::Point(Point::new(
            32.0 - MENU_WIDTH,
            36.0,
        )))
        .into()
}

/// A browser's own download can be paused, resumed or stopped: the
/// browser is there to do it
pub(crate) fn reaches(app: &App, item: &Item) -> bool {
    !item.mirror
        || app
            .snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.reaches(&item.browser))
}

/// The entries of a line's menu (None: a separator)
fn menu_entries(app: &App, line: &Line) -> Vec<Option<(&'static str, Message)>> {
    let id = line.item.id;
    let act = |label: &'static str, act: Act| Some((label, Message::Row(id, act)));
    let details = Some(("Details", Message::Details(Some(id))));
    match line.item.state {
        State::Done if line.gone => vec![
            details,
            act("Copy the address", Act::CopyLink),
            act("Download again", Act::Again),
            None,
            act("Remove from the list", Act::Forget),
        ],
        State::Done => vec![
            act("Show in folder", Act::ShowInFolder),
            details,
            act("Copy the address", Act::CopyLink),
            act("Download again", Act::Again),
            None,
            act("Remove from the list", Act::Forget),
            act("Move to the trash", Act::Trash),
        ],
        State::Failed => vec![
            details,
            act("Copy the address", Act::CopyLink),
            act("Download again", Act::Again),
            None,
            act("Remove from the list", Act::Forget),
        ],
        state => {
            let mut entries = Vec::new();
            // A browser's own download: the browser has its order
            if matches!(state, State::Waiting | State::Paused | State::Offline) && !line.item.mirror
            {
                entries.push(act("Download first", Act::First));
            }
            entries.push(details);
            entries.push(act("Copy the address", Act::CopyLink));
            entries.push(None);
            if reaches(app, &line.item) {
                entries.push(act("Stop and delete…", Act::Stop));
            } else {
                entries.push(act("Remove from the list", Act::Forget));
            }
            entries
        }
    }
}
