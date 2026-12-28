// Control Center: the family board's look (board.rs): the notes received
// and sent, and the page where one is written or answered.

use super::{
    Answered, Board, Message, Page, Person, Removing, Tab, To, Without,
    state::{Copy, Received, Sent},
};
use crate::common::two_lines;
use crate::i18n::{fill, tr, tr_n};
use crate::style;
use crate::style::Delivery;
use crate::tools_backup::{WEEKDAYS, joined};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::backup_status::Local;
use sterenn_apps::family_board::{MAX_CHARS, Note};

/// The note's field, which has the keyboard as the page opens
pub const NOTE: &str = "board-note";
/// The pictures next to the notes
const FACE: u16 = 40;
/// The choices of who a note is for, at most this many on a line
const ON_A_LINE: usize = 4;
/// The start of a note answered, at most this many characters: one line
const QUOTED: usize = 24;

pub fn view(board: &Board) -> Element<'_, Message> {
    match (board.page, &board.answering) {
        (Page::Home, _) => home(board),
        (Page::Write, None) => write(board),
        (Page::Write, Some(answered)) => reply(board, answered),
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

/// A note: who, with what can be done on the same line, when, the start of
/// the note it answers, its words, then where it stands
struct Row<'a> {
    picture: Element<'a, Message>,
    title: String,
    when: String,
    answers: Option<&'a str>,
    words: &'a str,
    stands: Option<Element<'a, Message>>,
    buttons: Vec<Element<'a, Message>>,
}

fn note_row(note: Row<'_>) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        ..
    } = theme::spacing();
    let first = widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(style::row_title(note.title).width(Length::Fill))
        .push(widget::row::with_children(note.buttons).spacing(space_xs));
    let gap = || widget::space::vertical().height(space_xxs);
    let mut lines = widget::column::with_capacity(7).push(first);
    if !note.when.is_empty() {
        lines = lines.push(caption(note.when));
    }
    if let Some(words) = note.answers {
        lines = lines.push(caption(fill(tr("In reply to “{}”"), &quoted(words))));
    }
    lines = lines
        .push(gap())
        .push(text::body(note.words).wrapping(Wrapping::WordOrGlyph));
    if let Some(stands) = note.stands {
        lines = lines.push(gap()).push(stands);
    }
    widget::row::with_capacity(2)
        .spacing(space_s)
        .push(note.picture)
        .push(lines.width(Length::Fill))
        .into()
}

/// The start of a note, cut after a word
fn quoted(words: &str) -> String {
    let line = words.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some((end, next)) = line.char_indices().nth(QUOTED) else {
        return line;
    };
    let start = &line[..end];
    // (a single word longer than that is cut where it is)
    let kept = match start.rfind(' ') {
        Some(space) if next != ' ' => &start[..space],
        _ => start,
    };
    format!("{}…", kept.trim_end())
}

fn caption<'a>(words: String) -> Element<'a, Message> {
    style::dim_caption(words).wrapping(Wrapping::Word).into()
}

/// "Today at 19:08", "Sunday at 10:12" within the week, else "December 5
/// at 8:30"
pub fn said(today: &Local, then: &Local) -> String {
    let day = match today.day - then.day {
        0 => return fill(tr("Today at {}"), &then.clock),
        1 => return fill(tr("Yesterday at {}"), &then.clock),
        2..=6 => usize::try_from(then.weekday)
            .ok()
            .and_then(|day| WEEKDAYS.get(day.checked_sub(1)?))
            .map(|day| tr("{weekday} at {time}").replace("{weekday}", tr(day))),
        _ => crate::when::day(then.month, then.mday)
            .map(|day| tr("{date} at {time}").replace("{date}", &day)),
    };
    // (the time last, through fill: "a la 1:05" in Spanish)
    fill(
        &day.unwrap_or_default().replace("{time}", "{}"),
        &then.clock,
    )
}

/// When a note was left, and whether for everyone (`moment`: said, empty
/// when the time could not be read)
fn when(moment: &str, all: bool) -> String {
    match (all, moment.is_empty()) {
        (false, _) => moment.to_owned(),
        (true, true) => tr("To the whole family.").to_owned(),
        (true, false) => fill(tr("{}, to the whole family"), moment),
    }
}

/// A note received, waiting or read, with what can be done with it (a
/// reply, when its author takes part). `user`: the name of an account that
/// was removed
fn received<'a>(
    board: &'a Board,
    note: &'a Note,
    person: Option<&'a Person>,
    user: &'a str,
    then: Element<'a, Message>,
) -> Element<'a, Message> {
    let mut buttons = Vec::with_capacity(2);
    if person.is_some_and(|person| !person.off) {
        buttons.push(
            widget::button::standard(tr("Reply…"))
                .on_press(Message::Reply(note.id.clone()))
                .into(),
        );
    }
    buttons.push(then);
    note_row(Row {
        picture: picture_of(person, FACE),
        title: person.map_or_else(|| user.to_owned(), |person| person.name.clone()),
        when: when(&board.said(note.written), note.all),
        answers: note.answers.as_deref(),
        words: &note.text,
        stands: None,
        buttons,
    })
}

fn waiting<'a>(board: &'a Board, note: &'a Note) -> Element<'a, Message> {
    let read =
        widget::button::standard(tr("Mark as read")).on_press(Message::Read(note.id.clone()));
    received(board, note, board.person(note.from), "", read.into())
}

fn read<'a>(board: &'a Board, entry: &'a Received) -> Element<'a, Message> {
    let id = entry.note.id.clone();
    let remove =
        widget::button::standard(tr("Remove…")).on_press(Message::Remove(Removing::Received(id)));
    let person = board.person_of(entry.note.from, &entry.user);
    received(board, &entry.note, person, &entry.user, remove.into())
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

fn sent<'a>(board: &'a Board, entry: &'a Sent) -> Element<'a, Message> {
    let name = |copy: &Copy| {
        board
            .person_of(copy.uid, &copy.user)
            .map_or_else(|| copy.user.clone(), |person| person.name.clone())
    };
    let (title, picture) = match entry.copies.first().filter(|_| !entry.all) {
        Some(copy) => (
            fill(tr("For {}"), &name(copy)),
            picture_of(board.person_of(copy.uid, &copy.user), FACE),
        ),
        None => (tr("For the whole family").to_owned(), family(FACE)),
    };
    let (state, least) = standing(entry, name, |at| board.clock_today(at));
    let stands = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(style::delivery_tick(least))
        .push(caption(state));
    let id = entry.copies.first().map(|copy| copy.id.clone());
    let remove = widget::button::standard(tr("Remove…"))
        .on_press_maybe(id.map(|id| Message::Remove(Removing::Sent(id))));
    note_row(Row {
        picture,
        title,
        when: board.said(entry.at),
        answers: entry.answers.as_deref(),
        words: &entry.text,
        stands: Some(stands.into()),
        buttons: vec![remove.into()],
    })
}

/// The question before a note goes: one that someone has not read goes
/// from their board too
pub fn remove_dialog(board: &Board) -> Option<Element<'_, Message>> {
    let removing = board.removing.as_ref()?;
    let unread = match removing {
        Removing::Received(_) => false,
        Removing::Sent(id) => board
            .sent
            .iter()
            .find(|entry| entry.is(id))
            .is_some_and(|entry| entry.copies.iter().any(|copy| copy.read.is_none())),
    };
    Some(
        widget::dialog()
            .title(tr("Remove this note?"))
            .body(if unread {
                tr("It also goes from the boards where it has not been read.")
            } else {
                tr("It only goes from your own board.")
            })
            .primary_action(
                widget::button::destructive(tr("Remove"))
                    .on_press(Message::ConfirmRemove(removing.clone())),
            )
            .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::KeepNote))
            .into(),
    )
}

/// Notes under a title, if there are any
fn group<'a>(
    title: Option<&'static str>,
    notes: Vec<Element<'a, Message>>,
) -> Option<Element<'a, Message>> {
    let section = match title {
        Some(title) => settings::section().title(tr(title)),
        None => settings::section(),
    };
    (!notes.is_empty()).then(|| {
        notes
            .into_iter()
            .fold(section, |section, note| section.add(note))
            .into()
    })
}

fn home(board: &Board) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let header = style::page_header_with(
        style::icon_disc("chat-symbolic", 44),
        tr("Family board"),
        vec![
            style::dim_caption(tr("Notes left on this computer."))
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
        .padding([space_xxs, space_m, 0, space_m])
        .push(header);
    if let Some(without) = without {
        content = content.push(plain(match without {
            Without::Alone => "The family board is for computers with several accounts.",
            Without::TurnedOff => "A parent turned the family board off.",
            Without::NotReady => {
                "The family board is not ready yet. It will be after the computer restarts."
            }
        }));
    } else {
        content = content.push(
            widget::segmented_control::horizontal(&board.tabs)
                .style(style::tabs())
                .on_activate(Message::Tab)
                .width(Length::Fill),
        );
        let notes = match board.tab {
            Tab::Received => {
                let new = board.notes.iter().map(|note| waiting(board, note));
                let read = board.received.iter().map(|entry| read(board, entry));
                [
                    group(Some("Family board|New"), new.collect()),
                    group(Some("Family board|Already read"), read.collect()),
                ]
            }
            Tab::Sent => {
                let sent = board.sent.iter().map(|entry| sent(board, entry));
                [group(None, sent.collect()), None]
            }
        };
        content = if notes.iter().all(Option::is_none) {
            content.push(plain("No notes for now."))
        } else {
            content.extend(notes.into_iter().flatten())
        };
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
                two_lines(style::row_title(title).into(), String::new()),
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
            .push(
                widget::button::suggested(tr("Write a note…"))
                    .on_press_maybe(board.someone().then_some(Message::Write)),
            );
        bottom = bottom.push(settings::section().add(switch)).push(buttons);
    }
    style::above_buttons(content, bottom, 480.0)
}

fn write(board: &Board) -> Element<'_, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let header = style::page_header(
        style::icon_disc("chat-symbolic", 44),
        tr("Write a note"),
        Some(tr("It shows once the person is at the screen.").to_owned()),
    );
    // The whole family first, then each person
    let choices: Vec<(To, Option<&Person>, String)> =
        std::iter::once((To::All, None, tr("The whole family").to_owned()))
            .chain(
                board
                    .takers()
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
    // (lines of the same length: five choices are three and two)
    let lines = choices.len().div_ceil(ON_A_LINE);
    let lines = choices.chunks(choices.len().div_ceil(lines)).map(|line| {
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
    let left = format!(
        "{} {}",
        characters_left(board),
        tr("Once read, a note stays for 30 days.")
    );
    let words = words_field(board, tr("The note"), left);
    let note = settings::section().add(whom).add(words);
    note_page(header, note, tr("Leave the note"))
}

/// A page where a note is written: the way back to the board above its
/// title, its content, then its buttons
fn note_page<'a>(
    header: Element<'a, Message>,
    note: settings::Section<'a, Message>,
    leave: &'a str,
) -> Element<'a, Message> {
    let space_m = theme::spacing().space_m;
    let up = style::up_link(tr("Family board"), Some(Message::Back));
    let content = widget::column::with_capacity(2)
        .spacing(space_m)
        .padding([0, space_m, 0, space_m])
        .push(style::below_up_link(up, header))
        .push(note);
    style::above_buttons(content, leave_buttons(leave), 480.0)
}

/// "140 characters left."
fn characters_left(board: &Board) -> String {
    let left = MAX_CHARS.saturating_sub(board.editor.text().chars().count());
    fill(
        tr_n("{} character left.", "{} characters left.", left as u64),
        &left.to_string(),
    )
}

/// The field a note is written in, under its title
fn words_field<'a>(board: &'a Board, title: &'a str, under: String) -> Element<'a, Message> {
    let field = style::text_area(&board.editor)
        .id(widget::Id::new(NOTE))
        .height(Length::Fixed(96.0))
        .on_action(Message::Edit);
    let words = widget::column::with_capacity(3)
        .spacing(theme::spacing().space_xs)
        .push(style::row_title(title))
        .push(field)
        .push(caption(under));
    style::with_field_error(words, board.problem.as_deref())
}

/// Cancel, and what leaves the note
fn leave_buttons<'a>(leave: &'a str) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    widget::row::with_capacity(3)
        .spacing(space_xs)
        .padding([space_s, space_m, space_m, space_m])
        .push(widget::space::horizontal())
        .push(widget::button::standard(tr("Cancel")).on_press(Message::Back))
        .push(widget::button::suggested(leave).on_press(Message::Leave))
        .into()
}

/// The page where a note is answered, its words before the person's eyes
fn reply<'a>(board: &'a Board, answered: &'a Answered) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let person = board.person(answered.note.from);
    let name = person.map_or("", |person| &person.name);
    let read = tr("Their note will be marked as read.");
    let header = style::page_header(
        picture_of(person, 44),
        fill(tr("Reply to {}"), name),
        answered.unread.then(|| read.to_owned()),
    );
    let theirs = widget::column::with_capacity(4)
        .push(style::row_title(tr("Their note")))
        .push(caption(when(
            &board.said(answered.note.written),
            answered.note.all,
        )))
        .push(widget::space::vertical().height(space_xxs))
        .push(text::body(&answered.note.text).wrapping(Wrapping::WordOrGlyph))
        .width(Length::Fill);
    let note = settings::section().add(theirs).add(words_field(
        board,
        tr("Your reply"),
        characters_left(board),
    ));
    note_page(header, note, tr("Reply"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A moment, `day` counted from any day
    fn moment(day: i64, weekday: u32, month: u32, mday: u32, clock: &str) -> Local {
        Local {
            day,
            weekday,
            month,
            mday,
            clock: clock.to_owned(),
        }
    }

    #[test]
    fn when_a_note_was_left() {
        let today = moment(100, 3, 12, 23, "20:00");
        let left = |days: i64, weekday, mday| {
            said(&today, &moment(100 - days, weekday, 12, mday, "19:08"))
        };
        assert_eq!(left(0, 3, 23), fill(tr("Today at {}"), "19:08"));
        assert_eq!(left(1, 2, 22), fill(tr("Yesterday at {}"), "19:08"));
        if sterenn_apps::host::in_english(crate::i18n::language()) {
            assert_eq!(left(3, 7, 20), "Sunday at 19:08");
            assert_eq!(left(6, 4, 17), "Thursday at 19:08");
            // A week ago or more: the same day of the week again
            assert_eq!(left(7, 3, 16), "December 16 at 19:08");
            assert_eq!(
                when("Today at 7:42", true),
                "Today at 7:42, to the whole family"
            );
        }
        assert_eq!(when("Today at 7:42", false), "Today at 7:42");
        // The time could not be read
        assert_eq!(when("", true), tr("To the whole family."));
        assert_eq!(when("", false), "");
    }

    #[test]
    fn the_start_of_a_note_answered() {
        assert_eq!(quoted("Is it\npacked?"), "Is it packed?");
        let exact = "é".repeat(QUOTED);
        assert_eq!(quoted(&exact), exact);
        assert_eq!(quoted(&format!("{exact}é")), format!("{exact}…"));
        // After a word, without the space
        assert_eq!(
            quoted("Do not eat the red apple yet"),
            "Do not eat the red apple…"
        );
        assert_eq!(quoted("Do not eat the red apples"), "Do not eat the red…");
    }

    /// On one line at the default size, beside the picture, in every
    /// language
    #[test]
    fn the_note_answered_stays_on_a_line() {
        use crate::text_width::{catalogs, in_catalog, width};
        const ROOM: f32 = 312.0;
        for (lang, catalog) in &catalogs("po/tools") {
            for words in [
                "On mange chez Mamie dimanche midi",
                "Kommst du mit zum Schwimmbad heute",
                "Who wants mushrooms and ham",
            ] {
                let line = fill(in_catalog(catalog, "In reply to “{}”"), &quoted(words));
                let width = width(&line, style::CAPTION);
                assert!(width <= ROOM, "{lang}: {line}: {width} px");
            }
        }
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
            answers: None,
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
        // Read on another day. Read with no receipt of its showing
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
