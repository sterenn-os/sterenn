// Control Center: the family board's look (board.rs): the notes received
// and sent, and the page where one is written.

use super::{
    Board, Message, Page, Person, To, Without,
    state::{Copy, Sent},
};
use crate::common::two_lines;
use crate::i18n::{fill, tr, tr_n};
use crate::style;
use crate::style::Delivery;
use crate::tools_backup::joined;
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::family_board::{MAX_CHARS, Note};

/// The note's field, which Write a note… gives the keyboard to
pub const NOTE: &str = "board-note";
/// The pictures next to the notes
const FACE: u16 = 40;
/// The choices of who a note is for, at most this many on a line
const ON_A_LINE: usize = 5;

pub fn view(board: &Board) -> Element<'_, Message> {
    match board.page {
        Page::Home => home(board),
        Page::Write => write(board),
    }
}

/// A person's picture (COSMIC's symbol for an account without one)
fn picture_of<'a>(person: Option<&Person>, size: u16) -> Element<'a, Message> {
    match person.and_then(|person| person.picture.clone()) {
        Some(handle) => widget::image(handle).width(size).height(size).into(),
        None => widget::icon::from_name("avatar-default-symbolic")
            .size(size)
            .into(),
    }
}

/// The symbol of the whole family
fn family<'a>(size: u16) -> Element<'a, Message> {
    style::icon_disc("system-users-symbolic", size)
}

/// A note: who, with what can be done on the same line, when, then its
/// words
fn note_row<'a>(
    picture: Element<'a, Message>,
    title: String,
    when: Element<'a, Message>,
    words: &'a str,
    buttons: Element<'a, Message>,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let first = widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(style::row_title(title).width(Length::Fill))
        .push(buttons);
    let lines = widget::column::with_capacity(4)
        .push(first)
        .push(when)
        .push(widget::space::vertical().height(space_xxs))
        .push(text::body(words).wrapping(Wrapping::Word))
        .width(Length::Fill);
    widget::row::with_capacity(2)
        .spacing(space_s)
        .push(picture)
        .push(lines)
        .into()
}

fn caption<'a>(words: String) -> Element<'a, Message> {
    style::dim_caption(words).wrapping(Wrapping::Word).into()
}

/// "Sent today at 7:42. Not received yet.": the parts that say something,
/// a full stop between them (a time not read yet leaves no lone one)
fn sentence<const N: usize>(parts: [&str; N]) -> String {
    let parts: Vec<&str> = parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect();
    let mut said = String::new();
    for (n, part) in parts.iter().enumerate() {
        said.push_str(part);
        if n + 1 < parts.len() {
            if !part.ends_with(['.', '!', '?']) {
                said.push('.');
            }
            said.push(' ');
        }
    }
    said
}

fn received<'a>(board: &'a Board, note: &'a Note) -> Element<'a, Message> {
    let person = board.person(note.from);
    let name = person.map_or_else(String::new, |person| person.name.clone());
    let when = sentence([
        if note.all {
            tr("To the whole family.")
        } else {
            ""
        },
        &board.said(note.written),
    ]);
    let buttons = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .push(widget::button::standard(tr("Reply…")).on_press(Message::Write(Some(note.from))))
        .push(
            widget::button::standard(tr("Family board|Read"))
                .on_press(Message::Read(note.id.clone())),
        );
    note_row(
        picture_of(person, FACE),
        name,
        caption(when),
        &note.text,
        buttons.into(),
    )
}

/// How far a note left got with one person
fn delivery(copy: &Copy) -> Delivery {
    if copy.read.is_some() {
        Delivery::Read
    } else if copy.seen.is_some() {
        Delivery::Received
    } else {
        Delivery::Sent
    }
}

/// "Sent today at 23:15" (empty when the time could not be read)
fn sent_when(board: &Board, moment: i64) -> String {
    let (Some(today), Some(then)) = (&board.today, board.times.get(&moment)) else {
        return String::new();
    };
    match today.day - then.day {
        0 => fill(tr("Sent today at {}"), &then.clock),
        1 => fill(tr("Sent yesterday at {}"), &then.clock),
        // (the time last, through fill: "a la 1:05" in Spanish)
        _ => fill(
            &tr("Sent {date} at {time}")
                .replace(
                    "{date}",
                    &crate::when::day(then.month, then.mday).unwrap_or_default(),
                )
                .replace("{time}", "{}"),
            &then.clock,
        ),
    }
}

/// Where a note left stands, and how far it got with everyone (the least of
/// them, as its mark shows): "Received, not read yet.", "Read by Léa.
/// Received by Tom." (`name`: a person's name, `read_today`: the time of a
/// moment of today)
fn standing(
    entry: &Sent,
    name: impl Fn(&Copy) -> String,
    read_today: impl Fn(i64) -> Option<String>,
) -> (String, Delivery) {
    let least = entry
        .copies
        .iter()
        .map(delivery)
        .min()
        .unwrap_or(Delivery::Sent);
    let names = |state: Delivery| -> Vec<String> {
        entry
            .copies
            .iter()
            .filter(|copy| delivery(copy) == state)
            .map(&name)
            .collect()
    };
    if entry.copies.iter().all(|copy| delivery(copy) == least) {
        let words = match (least, entry.copies.as_slice()) {
            (Delivery::Sent, _) => tr("Not received yet.").to_owned(),
            (Delivery::Received, _) => tr("Received, not read yet.").to_owned(),
            (Delivery::Read, [copy]) if !entry.all => {
                match copy.read.and_then(&read_today) {
                    // (the time through fill: "a la 1:05" in Spanish)
                    Some(time) => fill(tr("Read at {}."), &time),
                    None => tr("Read.").to_owned(),
                }
            }
            (Delivery::Read, _) => fill(tr("Read by {}."), &joined(&names(Delivery::Read))),
        };
        return (words, least);
    }
    let parts: Vec<String> = [
        (Delivery::Read, tr("Read by {}.")),
        (Delivery::Received, tr("Received by {}.")),
        (Delivery::Sent, tr("Not received yet by {}.")),
    ]
    .into_iter()
    .filter_map(|(state, words)| {
        let names = names(state);
        (!names.is_empty()).then(|| fill(words, &joined(&names)))
    })
    .collect();
    (parts.join(" "), least)
}

fn sent<'a>(board: &'a Board, at: usize, entry: &'a Sent) -> Element<'a, Message> {
    let one = entry.copies.first().filter(|_| !entry.all);
    let (title, picture) = match one {
        Some(copy) => {
            let person = board.person(copy.uid);
            let name = person.map_or_else(|| copy.user.clone(), |person| person.name.clone());
            (fill(tr("For {}"), &name), picture_of(person, FACE))
        }
        None => (tr("For the whole family").to_owned(), family(FACE)),
    };
    let (state, least) = standing(
        entry,
        |copy| {
            board
                .person(copy.uid)
                .map_or_else(|| copy.user.clone(), |person| person.name.clone())
        },
        |at| board.clock_today(at),
    );
    let when = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(style::delivery_tick(least))
        .push(caption(sentence([&sent_when(board, entry.at), &state])));
    let remove = widget::button::standard(tr("Remove…")).on_press(Message::Remove(at));
    note_row(picture, title, when.into(), &entry.text, remove.into())
}

/// The question before a note sent leaves the others' boards
pub fn remove_dialog(board: &Board) -> Option<Element<'_, Message>> {
    let at = board.removing?;
    Some(
        widget::dialog()
            .title(tr("Remove this note?"))
            .body(tr(
                "It is taken off the board of everyone it was for, read or not.",
            ))
            .primary_action(
                widget::button::destructive(tr("Remove")).on_press(Message::ConfirmRemove(at)),
            )
            .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::KeepNote))
            .into(),
    )
}

fn home(board: &Board) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let header = style::page_header_with(
        style::icon_disc("chat-symbolic", 44),
        tr("Family board"),
        vec![
            style::dim_caption(tr("Notes left between the accounts of this computer."))
                .wrapping(Wrapping::Word)
                .into(),
        ],
        Some(style::help_button(tr("Help on this app"), Message::Help)),
    );
    let plain = |words: &'static str| {
        settings::section().add(text::body(tr(words)).wrapping(Wrapping::Word))
    };
    let without = board.without();
    let mut content = widget::column::with_capacity(3)
        .spacing(space_m)
        .padding([space_s, space_m, 0, space_m])
        .push(header);
    if let Some(without) = without {
        content = content.push(plain(match without {
            Without::Alone => "The family board is for computers with several accounts.",
            Without::TurnedOff => "A parent turned the family board off.",
            Without::NotReady => {
                "The family board is not ready yet. It will be after the computer restarts."
            }
        }));
    } else if board.notes.is_empty() && board.sent.is_empty() {
        content = content.push(plain("No notes for now."));
    } else {
        if !board.notes.is_empty() {
            let section = board.notes.iter().fold(
                settings::section().title(tr("Notes received")),
                |section, note| section.add(received(board, note)),
            );
            content = content.push(section);
        }
        if !board.sent.is_empty() {
            let section = board.sent.iter().enumerate().fold(
                settings::section().title(tr("Notes sent")),
                |section, (at, entry)| section.add(sent(board, at, entry)),
            );
            content = content.push(section);
        }
    }
    // Pinned under the notes: whether the board opens at sign-in, and the
    // way to write one
    let mut bottom = widget::column::with_capacity(2)
        .spacing(space_s)
        .padding([space_s, space_m, space_m, space_m]);
    if without.is_none() {
        let on = !board.quiet;
        let title = tr("Open the board when I log in");
        let switch = style::switch_row(
            settings::item_row(vec![
                two_lines(
                    style::row_title(title).into(),
                    tr("Off: a notification tells you about new notes.").to_owned(),
                ),
                widget::toggler(on)
                    .on_toggle(|on| Message::Quiet(!on))
                    .into(),
            ])
            .spacing(space_s),
            title,
            Some(Message::Quiet(on)),
        );
        let buttons = widget::row::with_capacity(2)
            .spacing(space_xs)
            .push(widget::space::horizontal())
            .push(widget::button::suggested(tr("Write a note…")).on_press(Message::Write(None)));
        bottom = bottom.push(settings::section().add(switch)).push(buttons);
    }
    style::above_buttons(content, bottom, 480.0)
}

fn write(board: &Board) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let header = style::page_header(
        style::icon_disc("chat-symbolic", 44),
        tr("Write a note"),
        Some(tr("It shows when the person logs in.").to_owned()),
    );
    // The whole family first, then each person, five on a line
    let choices: Vec<(To, Option<&Person>, String)> =
        std::iter::once((To::All, None, tr("The whole family").to_owned()))
            .chain(
                board
                    .people
                    .iter()
                    .map(|person| (To::One(person.uid), Some(person), person.name.clone())),
            )
            .collect();
    let choice = |(to, person, name): &(To, Option<&Person>, String)| -> Element<'_, Message> {
        let picked = board.to == Some(*to);
        let said = style::chosen_name(name.clone(), picked);
        let button = match person.and_then(|person| person.picture.clone()) {
            Some(handle) => {
                style::picture_button(handle, style::PICTURE, picked, said, Message::To(*to))
            }
            None => style::round_button(
                match person {
                    Some(person) => picture_of(Some(person), style::PICTURE),
                    None => family(style::PICTURE),
                },
                style::PICTURE,
                picked,
                said,
                Message::To(*to),
            ),
        };
        let name = style::caption(name.clone()).center();
        widget::column::with_capacity(2)
            .spacing(space_xxs)
            .align_x(Alignment::Center)
            .push(button)
            .push(if picked {
                name.font(cosmic::font::semibold())
            } else {
                name
            })
            .width(Length::Fixed(72.0))
            .into()
    };
    let lines = choices.chunks(ON_A_LINE).map(|line| {
        line.iter()
            .fold(
                widget::row::with_capacity(line.len()).spacing(space_s),
                |row, entry| row.push(choice(entry)),
            )
            .apply(widget::container)
            .center_x(Length::Fill)
            .into()
    });
    let whom = widget::column::with_capacity(2)
        .spacing(space_s)
        .push(style::row_title(tr("Who is it for?")))
        .push(widget::column::with_children(lines).spacing(space_s));
    let left = MAX_CHARS.saturating_sub(board.editor.text().chars().count());
    let left = fill(
        tr_n("{} character left.", "{} characters left.", left as u64),
        &left.to_string(),
    );
    let field = style::text_area(&board.editor)
        .id(widget::Id::new(NOTE))
        .height(Length::Fixed(96.0))
        .on_action(Message::Edit);
    let words = widget::column::with_capacity(3)
        .spacing(space_xs)
        .push(style::row_title(tr("The note")))
        .push(field)
        .push(caption(format!(
            "{left} {}",
            tr("The note stays on the board for a week.")
        )));
    let content = widget::column::with_capacity(2)
        .spacing(space_m)
        .padding([space_s, space_m, 0, space_m])
        .push(header)
        .push(
            settings::section()
                .add(whom)
                .add(style::with_field_error(words, board.problem.as_deref())),
        );
    let buttons = widget::row::with_capacity(3)
        .spacing(space_xs)
        .padding([space_s, space_m, space_m, space_m])
        .push(widget::space::horizontal())
        .push(widget::button::standard(tr("Cancel")).on_press(Message::Back))
        .push(widget::button::suggested(tr("Leave the note")).on_press(Message::Leave));
    style::above_buttons(content, buttons, 480.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_stop_between_parts_only() {
        assert_eq!(
            sentence(["Sent today at 7:42", "Not received yet."]),
            "Sent today at 7:42. Not received yet."
        );
        assert_eq!(sentence(["", "Not received yet."]), "Not received yet.");
        assert_eq!(
            sentence(["To the whole family.", "Today at 7:42"]),
            "To the whole family. Today at 7:42"
        );
        assert_eq!(sentence(["", "Today at 7:42"]), "Today at 7:42");
        assert_eq!(
            sentence(["To the whole family.", ""]),
            "To the whole family."
        );
    }

    fn copy(user: &str, uid: u32, seen: Option<i64>, read: Option<i64>) -> Copy {
        Copy {
            user: user.into(),
            uid,
            id: format!("{uid:032x}"),
            seen,
            read,
        }
    }

    /// What the board says of a note left: its people by their login,
    /// 1_000 as "17:12" today
    fn says(all: bool, copies: Vec<Copy>) -> (String, Delivery) {
        let entry = Sent {
            all,
            text: "Pizza tonight!".into(),
            at: 500,
            copies,
        };
        standing(
            &entry,
            |copy| copy.user.clone(),
            |at| (at == 1_000).then(|| "17:12".to_owned()),
        )
    }

    #[test]
    fn sent_received_read() {
        assert_eq!(
            says(false, vec![copy("jules", 1001, None, None)]),
            (tr("Not received yet.").to_owned(), Delivery::Sent)
        );
        assert_eq!(
            says(false, vec![copy("jules", 1001, Some(600), None)]),
            (tr("Received, not read yet.").to_owned(), Delivery::Received)
        );
        assert_eq!(
            says(false, vec![copy("jules", 1001, Some(600), Some(1_000))]),
            (fill(tr("Read at {}."), "17:12"), Delivery::Read)
        );
        // Read on another day; read with no receipt of its showing
        assert_eq!(
            says(false, vec![copy("jules", 1001, None, Some(900))]),
            (tr("Read.").to_owned(), Delivery::Read)
        );
    }

    #[test]
    fn the_whole_family_by_name() {
        let family = |jules, lea, tom| {
            vec![
                copy("jules", 1001, jules, None),
                copy("lea", 1002, lea, lea),
                copy("tom", 1003, tom, None),
            ]
        };
        // The mark: the least of them
        assert_eq!(
            says(true, family(None, Some(700), Some(600))),
            (
                [
                    fill(tr("Read by {}."), "lea"),
                    fill(tr("Received by {}."), "tom"),
                    fill(tr("Not received yet by {}."), "jules"),
                ]
                .join(" "),
                Delivery::Sent
            )
        );
        assert_eq!(
            says(true, family(Some(600), None, Some(600))),
            (
                [
                    fill(
                        tr("Received by {}."),
                        &joined(&["jules".into(), "tom".into()])
                    ),
                    fill(tr("Not received yet by {}."), "lea"),
                ]
                .join(" "),
                Delivery::Sent
            )
        );
        // Everyone at the same point: no names but the readers'
        assert_eq!(
            says(true, family(None, None, None)),
            (tr("Not received yet.").to_owned(), Delivery::Sent)
        );
        let read = vec![
            copy("lea", 1002, Some(600), Some(1_000)),
            copy("tom", 1003, None, Some(800)),
        ];
        assert_eq!(
            says(true, read),
            (
                fill(tr("Read by {}."), &joined(&["lea".into(), "tom".into()])),
                Delivery::Read
            )
        );
        // A family of two: the note for everyone names who read it
        assert_eq!(
            says(true, vec![copy("lea", 1002, None, Some(1_000))]),
            (fill(tr("Read by {}."), "lea"), Delivery::Read)
        );
    }
}
