//! The Downloads window's quieter panels: Settings, a file's Details and
//! the explanation shown before the first download

use crate::downloads_client::{self as client, Line};
use crate::downloads_view::{arrived, caption, frame, item_name};
use crate::{Act, App, Message};
use cosmic::iced::Length;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::downloads_list::{self as list, State};
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::{style, units};

/// The list before the first download: how files get here
pub fn first_time<'a>() -> Element<'a, Message> {
    let explains =
        |icon: &'static str, title: &'static str, about: &'static str| -> Element<'a, Message> {
            let lines = widget::column::with_capacity(2)
                .spacing(2)
                .push(style::row_title(tr(title)))
                .push(caption(tr(about)))
                .width(Length::Fill);
            settings::item_row(vec![style::symbol(icon, 24).into(), lines.into()])
                .spacing(theme::spacing().space_s)
                .into()
        };
    settings::section()
        .title(tr("How files get here"))
        .add(explains(
            "list-add-symbolic",
            "A link from elsewhere",
            "Use Add links…, paste one with Ctrl + V, or drop one on this window.",
        ))
        .add(explains(
            "network-wireless-symbolic",
            "A cut no longer loses a download",
            "It waits for the connection and resumes from where it stopped, even the next day.",
        ))
        .add(explains(
            "view-grid-symbolic",
            "Large files come in several parts",
            "Over 100 MB, as many parts at once as the site allows, up to eight: often faster. Two large files at a time.",
        ))
        .add(explains(
            "system-search-symbolic",
            "Found by kind, by day, by name",
            "The menu sorts the files by kind; the search finds a word of their name or their site.",
        ))
        .into()
}

/// A switch with what happens on and off
fn switch<'a>(
    title: &'static str,
    on: bool,
    first: &'static str,
    second: &'static str,
    flip: fn(bool) -> Message,
) -> Element<'a, Message> {
    style::switch_row(
        settings::item_row(vec![
            widget::column::with_capacity(3)
                .spacing(2)
                .push(style::row_title(tr(title)))
                .push(caption(tr(first)))
                .push(caption(tr(second)))
                .width(Length::Fill)
                .into(),
            widget::toggler(on).on_toggle(flip).into(),
        ])
        .spacing(theme::spacing().space_s),
        tr(title),
        Some(flip(!on)),
    )
}

pub fn settings_page(app: &App) -> Element<'_, Message> {
    let settings = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings)
        .unwrap_or_default();
    let how = settings::section()
        .title(tr("How files are handled"))
        .add(switch(
            "Leave room for the others",
            settings.room,
            "On: downloads use about half of the connection, so calls and games stay smooth.",
            "Off: downloads use all of it.",
            Message::Room,
        ))
        .add(switch(
            "Keep the computer awake",
            settings.awake,
            "On (recommended): it does not go to sleep while a file is downloading.",
            "Off: it may go to sleep. Downloads resume when it wakes.",
            Message::Awake,
        ));
    let browsers = browsers(app, settings.take);
    let finished = app
        .lines()
        .iter()
        .any(|line| line.item.state == State::Done || line.item.state == State::Failed);
    let list = settings::section().title(tr("The list")).add(
        settings::item_row(vec![
            widget::column::with_capacity(2)
                .spacing(2)
                .push(style::row_title(tr("Finished downloads")))
                .push(caption(tr(
                    "A line leaves the list by itself after 3 months. The files stay where they are.",
                )))
                .width(Length::Fill)
                .into(),
            widget::button::standard(tr("Clear the list…"))
                .on_press_maybe(finished.then_some(Message::ClearAsk))
                .into(),
        ])
        .spacing(theme::spacing().space_s),
    );
    let content = widget::column::with_capacity(3)
        .spacing(theme::spacing().space_m)
        .push_maybe(browsers)
        .push(how)
        .push(list);
    frame(
        "preferences-system-symbolic",
        tr("Settings").to_owned(),
        tr("How downloads are handled. Nothing technical to set.").to_owned(),
        None,
        content.into(),
    )
}

/// The browsers that come with their extension, or that spoke to the
/// engine: whether each is connected, and whether their large files come
/// here
fn browsers<'a>(app: &App, take: bool) -> Option<Element<'a, Message>> {
    let seen = |id: &str| {
        app.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.seen(id))
    };
    let shown: Vec<&list::Browser> = list::BROWSERS
        .iter()
        .filter(|browser| seen(browser.id) || std::path::Path::new(browser.extension).exists())
        .collect();
    if shown.is_empty() {
        return None;
    }
    let mut section = settings::section().title(tr("Browsers"));
    for browser in shown {
        // Where it stands, as in Control Center: a green tick once connected
        let (icon, words): (Element<'a, Message>, _) = if seen(browser.id) {
            (
                style::done_icon(24),
                tr("Connected: its downloads show in this list."),
            )
        } else {
            (
                style::symbol("web-browser-symbolic", 24).into(),
                tr("Open it once to connect it."),
            )
        };
        section = section.add(
            settings::item_row(vec![
                icon,
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(style::row_title(browser.name))
                    .push(caption(words))
                    .width(Length::Fill)
                    .into(),
            ])
            .spacing(theme::spacing().space_s),
        );
    }
    section = section.add(switch(
        "Take over large downloads",
        take,
        "On (recommended): files over 100 MB come here in several parts and resume after a cut.",
        "Off: the browser keeps them. They still show in this list.",
        Message::Take,
    ));
    Some(section.into())
}

/// A file's details, in COSMIC's side panel
pub fn details<'a>(app: &'a App, line: &'a Line) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let item = &line.item;
    let fact = |name: &'static str, value: String| -> Element<'a, Message> {
        settings::item_row(vec![
            caption(tr(name)),
            text::body(value)
                .align_x(cosmic::iced::alignment::Horizontal::Right)
                .into(),
        ])
        .into()
    };
    let mut facts = settings::section();
    if let Some(size) = item.size {
        facts = facts.add(fact("Size", units::size(size)));
    }
    if item.state == State::Done {
        facts = facts.add(fact("Arrived", arrived(app, item.ended)));
    }
    facts = facts.add(fact("From", item.site().to_owned()));
    if !item.browser.is_empty() {
        facts = facts.add(fact(
            "Started in",
            list::browser_name(&item.browser).to_owned(),
        ));
    }
    let folder = item
        .folder
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    facts = facts.add(fact("Folder", folder));
    let picture: Element<'a, Message> = match &line.thumbnail {
        Some(path) => widget::image(widget::image::Handle::from_path(path))
            .width(Length::Fill)
            .into(),
        None => widget::icon::from_name(client::icon_name(item))
            .size(96)
            .apply(widget::container)
            .center_x(Length::Fill)
            .into(),
    };
    let mut column = widget::column::with_capacity(7)
        .spacing(space_s)
        .push(picture)
        .push(text::heading(item_name(line)).wrapping(Wrapping::WordOrGlyph));
    if item.state == State::Done && !line.gone {
        let open: Element<'a, Message> = if list::is_program(&item.name) {
            widget::space::horizontal().width(0).into()
        } else {
            widget::button::suggested(tr("Open"))
                .on_press(Message::Row(item.id, Act::Open))
                .into()
        };
        column = column.push(
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .push(open)
                .push(
                    widget::button::standard(tr("Show in folder"))
                        .on_press(Message::Row(item.id, Act::ShowInFolder)),
                ),
        );
    }
    column = column.push(facts);
    let toggle = widget::button::standard(tr("Technical details"))
        .trailing_icon(style::symbol_handle(
            if app.technical {
                "go-up-symbolic"
            } else {
                "go-down-symbolic"
            },
            0,
        ))
        .on_press(Message::Technical(!app.technical));
    column = column.push(toggle);
    if app.technical {
        let yes_no = |yes: bool| if yes { tr("Yes") } else { tr("No") }.to_owned();
        let mut more = settings::section().add(fact("Resumes after a cut", yes_no(item.resumable)));
        if item.state == State::Running && item.connections > 0 {
            more = more.add(fact("Parts at once", item.connections.to_string()));
        }
        if item.state == State::Running && item.speed > 0 {
            more = more.add(fact("Speed", fill(tr("{}/s"), &units::size(item.speed))));
        }
        column = column.push(more);
    }
    column.into()
}
