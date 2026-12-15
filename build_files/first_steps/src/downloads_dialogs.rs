// The window's dialogs: "Add links" (what the links are, before
// downloading), a file already here, "Stop and delete", "Clear the list".

use crate::downloads_client::Looked;
use crate::{App, Dialog, Message};
use cosmic::iced::Alignment;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget;
use cosmic::{Element, theme};
use sterenn_apps::downloads_list::{Problem, site};
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    "Add links",
    "Paste one or more addresses, one per line. Files arrive in your Downloads folder.",
    "Looking at the links…",
    "Files: {} · {} in all",
    "{} free",
    "Not enough room on this computer: {} missing.",
    "Starts once the connection to the site is back: {}",
    "And {} more links left aside.",
    "Download",
    "Cancel",
    "You already have this file",
    "“{}” is already in your Downloads folder.",
    "Show the file",
    "Download again",
    "Stop and delete this download?",
    "What arrived of “{}” is deleted. To come back to it later, use Pause instead.",
    "Stop and delete",
    "Clear the list?",
    "The finished downloads leave the list. The files stay in your Downloads folder.",
    "Clear the list",
];

/// The links field, focused when the dialog opens
pub const LINKS: &str = "downloads-links";

pub fn dialog(app: &App) -> Option<Element<'_, Message>> {
    match app.dialog.as_ref()? {
        Dialog::Add {
            links,
            looked,
            looking,
            ..
        } => Some(add(app, links, looked.as_deref(), *looking)),
        Dialog::Duplicate { looked } => {
            let name = looked
                .iter()
                .find(|look| look.duplicate.is_some())
                .map_or("", |look| look.name.as_str());
            Some(
                widget::dialog()
                    .title(tr("You already have this file"))
                    .body(fill(tr("“{}” is already in your Downloads folder."), name))
                    .primary_action(widget::button::suggested(tr("Show the file")).on_press(Message::ShowDuplicate))
                    .secondary_action(widget::button::standard(tr("Download again")).on_press(Message::DownloadAgain))
                    .tertiary_action(widget::button::text(tr("Cancel")).on_press(Message::CloseDialog))
                    .into(),
            )
        }
        Dialog::Stop(id) => {
            let name = app.line(*id).map_or(String::new(), |line| line.item.name.clone());
            Some(
                widget::dialog()
                    .title(tr("Stop and delete this download?"))
                    .body(fill(
                        tr("What arrived of “{}” is deleted. To come back to it later, use Pause instead."),
                        &name,
                    ))
                    .primary_action(widget::button::destructive(tr("Stop and delete")).on_press(Message::StopConfirmed))
                    .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog))
                    .into(),
            )
        }
        Dialog::Clear => Some(
            widget::dialog()
                .title(tr("Clear the list?"))
                .body(tr("The finished downloads leave the list. The files stay in your Downloads folder."))
                .primary_action(widget::button::destructive(tr("Clear the list")).on_press(Message::ClearConfirmed))
                .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog))
                .into(),
        ),
    }
}

/// A probe's word for a site out of reach (no connection, or it does not
/// answer)
pub const OFFLINE: &str = "offline";
/// The links left aside named one by one, then counted
const SHOWN_ASIDE: usize = 3;

/// Why a link is not a file to download, in words
fn problem(word: &str) -> &'static str {
    crate::downloads_view::problem_words(Problem::from_word(word))
}

fn caption<'a>(words: String) -> Element<'a, Message> {
    style::dim_caption(words).wrapping(Wrapping::Word).into()
}

fn warning<'a>(words: String) -> Element<'a, Message> {
    widget::text::caption(words)
        .wrapping(Wrapping::Word)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .into()
}

/// "Add links": a field of several lines, and what the links are once the
/// engine looked at them: how many files, how large, left aside what is
/// not a file
fn add<'a>(
    app: &'a App,
    links: &'a widget::text_editor::Content<cosmic::Renderer>,
    looked: Option<&'a [Looked]>,
    looking: bool,
) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let mut control = widget::column::with_capacity(4).spacing(space_xxs).push(
        style::text_area(links)
            .id(widget::Id::new(LINKS))
            .on_action(Message::Edit)
            .height(112),
    );
    let mut ready = false;
    if looking {
        control = control.push(caption(tr("Looking at the links…").to_owned()));
    } else if let Some(looked) = looked {
        // A site out of reach right now is still downloaded: the engine
        // waits for the connection
        let good: Vec<&Looked> = looked
            .iter()
            .filter(|look| look.problem.is_empty() || look.problem == OFFLINE)
            .collect();
        let waits: Vec<&str> = good
            .iter()
            .filter(|look| look.problem == OFFLINE)
            .map(|look| site(&look.link))
            .collect();
        let aside: Vec<&Looked> = looked
            .iter()
            .filter(|look| !look.problem.is_empty() && look.problem != OFFLINE)
            .collect();
        ready = !good.is_empty();
        if ready {
            let size: u64 = good.iter().filter_map(|look| look.size).sum();
            let free = app.snapshot.as_ref().map_or(0, |snapshot| snapshot.free);
            let mut words = tr("Files: {} · {} in all")
                .replacen("{}", &good.len().to_string(), 1)
                .replacen("{}", &units::size(size), 1);
            if free > 0 {
                words = format!("{words} · {}", fill(tr("{} free"), &units::size(free)));
            }
            control = control.push(
                widget::row::with_capacity(2)
                    .spacing(space_xxs)
                    .align_y(Alignment::Center)
                    .push(style::done_tick())
                    .push(caption(words)),
            );
            if free > 0 && size + 200_000_000 > free {
                control = control.push(warning(fill(
                    tr("Not enough room on this computer: {} missing."),
                    &units::size(size + 200_000_000 - free),
                )));
            }
        }
        if !waits.is_empty() {
            control = control.push(caption(fill(
                tr("Starts once the connection to the site is back: {}"),
                &waits.join(", "),
            )));
        }
        for look in aside.iter().take(SHOWN_ASIDE) {
            control = control.push(warning(format!(
                "{}: {}",
                site(&look.link),
                problem(&look.problem)
            )));
        }
        if aside.len() > SHOWN_ASIDE {
            control = control.push(warning(fill(
                tr("And {} more links left aside."),
                &(aside.len() - SHOWN_ASIDE).to_string(),
            )));
        }
    }
    widget::dialog()
        .title(tr("Add links"))
        .body(tr(
            "Paste one or more addresses, one per line. Files arrive in your Downloads folder.",
        ))
        .control(control)
        .primary_action(
            widget::button::suggested(tr("Download"))
                .on_press_maybe(ready.then_some(Message::Download)),
        )
        .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog))
        .into()
}
