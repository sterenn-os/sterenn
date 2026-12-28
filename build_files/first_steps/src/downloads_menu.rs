// A line's menu (its entries change with where the line stands), its keys,
// and whether the window can act on a browser's own download.

use crate::downloads_client::Line;
use crate::{Act, App, Message};
use cosmic::app::Task;
use cosmic::iced::{Length, Point};
use cosmic::widget::{self, text};
use cosmic::{Element, theme};
use sterenn_apps::downloads_list::{Item, NO_KEY, State};
use sterenn_apps::i18n::tr;
use sterenn_apps::menu_keys::{self, MenuKey};

const MENU_WIDTH: f32 = 250.0;

/// A line's menu: the symbol, and the menu open under it
pub(crate) fn more<'a>(app: &App, line: &Line) -> Element<'a, Message> {
    let id = line.item.id;
    let open = app.menu == Some(id);
    let button = widget::button::icon(widget::icon::from_name("view-more-symbolic"))
        .name(tr("More actions"))
        .id(more_id(id))
        .on_press(Message::Menu(if open { None } else { Some(id) }));
    let button = sterenn_apps::tip::above(button, tr("More actions"));
    if !open {
        return button;
    }
    let entries = menu_entries(app, line);
    let mut list = widget::column::with_capacity(entries.len());
    let mut at = 0;
    for entry in entries {
        list = match entry {
            None => {
                list.push(widget::container(widget::divider::horizontal::light()).padding([4, 12]))
            }
            Some((label, message)) => {
                at += 1;
                list.push(
                    widget::button::custom(text::body(tr(label)))
                        .id(menu_keys::entry(at - 1))
                        .class(theme::Button::MenuItem)
                        .padding([8, 16])
                        .width(Length::Fill)
                        .on_press(message),
                )
            }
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

/// The ⋮ button of a line: the keyboard comes back to it
fn more_id(id: u64) -> widget::Id {
    widget::Id::new(format!("more-{id}"))
}

/// After each message: the window's own Tab order waits while a menu is
/// open. The first entry gets the keyboard when one opens, and the ⋮ button
/// gets it back when it closes (unless a question took its place). What did
/// not work shows over the page, and its menu closes
pub(crate) fn after(app: &mut App, before: Option<u64>, task: Task<Message>) -> Task<Message> {
    if !app.cards.is_empty() {
        app.menu = None;
    }
    app.core.set_keyboard_nav(app.menu.is_none());
    match (before, app.menu) {
        (before, Some(id)) if before != Some(id) => {
            app.menu_at = 0;
            Task::batch([task, menu_keys::focus(0)])
        }
        (Some(id), None) if app.dialog.is_none() && app.cards.is_empty() => {
            Task::batch([task, cosmic::iced::widget::operation::focus(more_id(id))])
        }
        _ => task,
    }
}

/// A key while a line's menu is open
pub(crate) fn key(app: &mut App, key: MenuKey) -> Task<Message> {
    let Some(line) = app.menu.and_then(|id| app.line(id)) else {
        return Task::none();
    };
    let messages: Vec<Message> = menu_entries(app, line)
        .into_iter()
        .flatten()
        .map(|(_, message)| message)
        .collect();
    match key {
        MenuKey::Close => {
            app.menu = None;
            Task::none()
        }
        MenuKey::Run => match messages.get(app.menu_at) {
            Some(message) => cosmic::Application::update(app, message.clone()),
            None => Task::none(),
        },
        key => {
            app.menu_at = menu_keys::step(app.menu_at, messages.len(), key);
            menu_keys::focus(app.menu_at)
        }
    }
}

/// A browser's own download can be paused, resumed or stopped: the
/// browser is there to do it, and still knows it
pub(crate) fn reaches(app: &App, item: &Item) -> bool {
    !item.mirror
        || (item.key != NO_KEY
            && app
                .snapshot
                .as_ref()
                .is_some_and(|snapshot| snapshot.reaches(&item.browser)))
}

/// The words of the open menu, None when none is open or its line is gone
pub(crate) fn labels(app: &App) -> Option<Vec<Option<&'static str>>> {
    let line = app.line(app.menu?)?;
    let entries = menu_entries(app, line).into_iter();
    Some(entries.map(|entry| entry.map(|(label, _)| label)).collect())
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
