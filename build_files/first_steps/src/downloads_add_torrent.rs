// "Add links" for torrents: what the engine found at a magnet link, a
// .torrent's address or a .torrent file of this computer (its name, its
// files, its size), everything or the files chosen, and the question asked
// once before the first one. A torrent's files in its details, their boxes
// still open while it downloads.

use crate::downloads_add::{self, Adding, caption, note};
use crate::downloads_client::{self as client, TorrentLook};
use crate::downloads_words::torrent_problem_words;
use crate::{App, Dialog, Message};
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, Column, settings};
use cosmic::{Apply, Element, theme};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::time::Duration;
use sterenn_apps::downloads_list::{Problem, site};
use sterenn_apps::downloads_torrent_list as torrent_list;
use sterenn_apps::i18n::{fill, tr, tr_n};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    "Download torrents?",
    "A torrent arrives in pieces from other people’s computers, and every piece is checked.",
    "Your computer sends them no piece. They still see your Internet address while the torrent downloads.",
    "While the torrent downloads, your computer also sends them pieces of it. They see your Internet address.",
    "Only download what you are allowed to get this way. Downloading a protected film, music or game is illegal in most countries.",
    // The choice of a torrent's files: all of them, or some
    "Everything: {} file",
    "Everything: {} files",
    "Choose the files",
    "Tick the files to download.",
    "Too many files to choose one by one: everything comes.",
    "The list of files comes once the download starts.",
    "While it downloads, your computer also sends pieces to the others.",
    "Torrents are left aside.",
    "And {} more torrent.",
    "And {} more torrents.",
    "Files of this torrent",
];

/// A magnet link's list of files comes from the others (the engine waits
/// 45 s for it), a .torrent from its site
const LOOK_WAIT: Duration = Duration::from_secs(120);
/// The torrents shown with their name, then counted
const SHOWN: usize = 3;

/// The torrents of "Add links"
#[derive(Default)]
pub struct Torrents {
    /// The torrent links of the field, as typed
    pub links: Vec<String>,
    pub found: Option<Vec<TorrentLook>>,
    pub looking: bool,
    /// "Continue" to the question in this dialog, "Not now"
    pub yes: bool,
    pub declined: bool,
    /// A parent did not allow torrents
    pub off: bool,
    /// "Choose the files" rather than everything, and the boxes ticked
    pub choose: bool,
    pub ticked: BTreeSet<usize>,
}

#[derive(Clone, Debug)]
pub enum TorrentMessage {
    /// What the engine found (the look's number)
    Looked(u64, Result<Value, String>),
    /// The question: Continue, or Not now
    Answer(bool),
    Choose(usize),
    Tick(usize, bool),
    /// A line's files, for its details
    Files(u64, Result<Value, String>),
    /// A box of the details, ticked or cleared
    Chosen(u64, usize, bool),
}

/// A file of a line's torrent, in its details
#[derive(Clone, Debug)]
pub struct TorrentFile {
    pub name: String,
    pub size: u64,
    pub chosen: bool,
}

impl Torrents {
    /// Back to nothing found, once the links change
    pub fn edited(&mut self) {
        self.found = None;
        self.looking = false;
        self.off = false;
        self.choose = false;
        self.ticked.clear();
    }

    /// The torrents found that can come
    pub fn ready(&self) -> Vec<&TorrentLook> {
        self.found
            .iter()
            .flatten()
            .filter(|torrent| torrent.problem.is_empty() && !torrent.hash.is_empty())
            .collect()
    }

    /// One torrent of several files, few enough to choose them one by one
    fn choice(&self) -> Option<&TorrentLook> {
        match self.ready().as_slice() {
            [torrent] if torrent.count > 1 && torrent.files.len() == torrent.count => Some(torrent),
            _ => None,
        }
    }

    fn choosing(&self) -> bool {
        self.choose && self.choice().is_some()
    }

    /// What will come: files, bytes, and whether a size is not known yet
    pub fn coming(&self) -> (usize, u64, bool) {
        if self.choosing() {
            let files = self
                .choice()
                .map_or(&[][..], |torrent| torrent.files.as_slice());
            let size = self
                .ticked
                .iter()
                .filter_map(|at| files.get(*at))
                .map(|(_, size)| size)
                .sum();
            return (self.ticked.len(), size, false);
        }
        self.ready()
            .iter()
            .fold((0, 0, false), |(count, size, unknown), torrent| {
                (
                    count + torrent.count.max(1),
                    size + torrent.size.unwrap_or(0),
                    unknown || torrent.size.is_none(),
                )
            })
    }

    /// "Download" waits for one box at least, when the files are chosen
    pub fn holds_back(&self) -> bool {
        self.choosing() && self.ticked.is_empty()
    }

    /// The requests of "Download"
    pub fn requests(&self) -> Vec<Value> {
        let choosing = self.choosing();
        self.ready()
            .iter()
            .map(|torrent| {
                let mut request = json!({ "do": "add_torrent", "hash": torrent.hash });
                if choosing {
                    request["files"] = json!(self.ticked);
                }
                request
            })
            .collect()
    }
}

/// A parent did not allow torrents, the person said yes to them; not
/// known yet (a torrent the window was started with): the engine's answer
/// asks the question, or says a parent did not allow them
pub fn access(app: &App) -> (bool, bool) {
    app.snapshot.as_ref().map_or((false, true), |snapshot| {
        (snapshot.torrents_off, snapshot.settings.torrents)
    })
}

/// The question first, the first time: the dialog waits behind it
pub fn ask_first(adding: &Adding, (off, allowed): (bool, bool)) -> bool {
    let torrents = &adding.torrent;
    !torrents.links.is_empty() && !off && !allowed && !torrents.yes && !torrents.declined
}

/// Looks at the torrents of the field (none once "Not now" was said, or
/// where a parent did not allow them)
pub fn look(adding: &mut Adding, (off, _): (bool, bool)) -> Option<Task<Message>> {
    let torrents = &mut adding.torrent;
    if torrents.links.is_empty() || torrents.declined {
        return None;
    }
    if off {
        torrents.off = true;
        return None;
    }
    torrents.looking = true;
    let (files, links): (Vec<&String>, Vec<&String>) = torrents
        .links
        .iter()
        .partition(|link| client::torrent_file(link).is_some());
    let files: Vec<String> = files
        .iter()
        .filter_map(|link| client::torrent_file(link))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    let at = adding.typed;
    Some(Task::perform(
        client::ask_waiting(
            json!({ "do": "torrent", "links": links, "files": files }),
            LOOK_WAIT,
        ),
        move |answer| cosmic::Action::App(Message::Torrent(TorrentMessage::Looked(at, answer))),
    ))
}

pub fn update(app: &mut App, message: TorrentMessage) -> Task<Message> {
    match message {
        TorrentMessage::Answer(yes) => return answer(app, yes),
        TorrentMessage::Files(id, answer) => {
            if app.details == Some(id) {
                app.torrent_files = answer.ok().map(|answer| (id, files_of(&answer)));
            }
            return Task::none();
        }
        TorrentMessage::Chosen(id, at, chosen) => {
            if let Some((_, files)) = app.torrent_files.as_mut()
                && let Some(file) = files.get_mut(at)
            {
                file.chosen = chosen;
            }
            let request = json!({ "do": "torrent_choose", "id": id, "file": at, "chosen": chosen });
            return Task::perform(
                async move {
                    client::ask(request).await?;
                    client::ask(json!({ "do": "torrent_files", "id": id })).await
                },
                move |answer| {
                    cosmic::Action::App(Message::Torrent(TorrentMessage::Files(id, answer)))
                },
            );
        }
        _ => {}
    }
    let at = match &message {
        TorrentMessage::Looked(at, _) => Some(*at),
        _ => None,
    };
    let Some(adding) = downloads_add::adding(app, at) else {
        return Task::none();
    };
    match message {
        TorrentMessage::Looked(_, Ok(answer)) => {
            let torrents = &mut adding.torrent;
            torrents.looking = false;
            if answer.get("off").and_then(Value::as_bool) == Some(true) {
                torrents.off = true;
            } else if answer.get("ask").and_then(Value::as_bool) == Some(true) {
                torrents.yes = false;
                if let Some(Dialog::Add(adding)) = app.dialog.take() {
                    app.dialog = Some(Dialog::Torrents(Some(adding)));
                }
            } else {
                torrents.found = Some(TorrentLook::read(&answer));
            }
        }
        TorrentMessage::Looked(_, Err(error)) => {
            adding.torrent.looking = false;
            app.failed(&error);
        }
        TorrentMessage::Choose(at) => adding.torrent.choose = at == 1,
        TorrentMessage::Tick(at, on) => {
            if on {
                adding.torrent.ticked.insert(at);
            } else {
                adding.torrent.ticked.remove(&at);
            }
        }
        _ => {}
    }
    Task::none()
}

/// "Continue" is kept by the engine, then the links are looked at again;
/// "Not now" leaves the torrents aside
fn answer(app: &mut App, yes: bool) -> Task<Message> {
    let Some(Dialog::Torrents(Some(mut adding))) = app.dialog.take() else {
        return Task::none();
    };
    let at = adding.typed;
    if yes {
        adding.torrent.yes = true;
    } else {
        adding.torrent.declined = true;
    }
    app.dialog = Some(Dialog::Add(adding));
    if yes {
        Task::perform(
            client::ask(json!({ "do": "set", "torrents": true })),
            move |_| cosmic::Action::App(Message::Look(at)),
        )
    } else {
        Task::done(cosmic::Action::App(Message::Look(at)))
    }
}

/// "Download torrents?", asked once
pub fn question<'a>(app: &App) -> Element<'a, Message> {
    let sends = app
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.settings.send && !snapshot.child);
    let sending = if sends {
        tr(
            "While the torrent downloads, your computer also sends them pieces of it. They see your Internet address.",
        )
    } else {
        tr(
            "Your computer sends them no piece. They still see your Internet address while the torrent downloads.",
        )
    };
    let body = format!(
        "{}\n\n{}\n\n{}",
        tr(
            "A torrent arrives in pieces from other people’s computers, and every piece is checked."
        ),
        sending,
        tr(
            "Only download what you are allowed to get this way. Downloading a protected film, music or game is illegal in most countries."
        ),
    );
    widget::dialog()
        .title(tr("Download torrents?"))
        .body(body)
        .primary_action(
            widget::button::suggested(tr("Continue"))
                .on_press(Message::Torrent(TorrentMessage::Answer(true))),
        )
        .secondary_action(
            widget::button::standard(tr("Not now"))
                .on_press(Message::Torrent(TorrentMessage::Answer(false))),
        )
        .into()
}

/// A torrent in the dialog: a folder or the file's icon, its name, how
/// many files and how large
fn preview<'a>(torrent: &TorrentLook) -> Element<'a, Message> {
    let icon = if torrent.folder {
        "folder"
    } else {
        "text-x-generic"
    };
    let mut about = vec![tr("Torrent").to_owned()];
    match torrent.size {
        Some(size) => {
            if torrent.folder {
                about.push(fill(
                    tr_n("{} file", "{} files", torrent.count as u64),
                    &torrent.count.to_string(),
                ));
            }
            about.push(units::size(size));
        }
        None => about.push(tr("The list of files comes once the download starts.").to_owned()),
    }
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(
            widget::icon::from_name(icon)
                .size(48)
                .apply(widget::container)
                .center_x(64)
                .center_y(56),
        )
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(
                    style::row_title(torrent.name.clone())
                        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(2))),
                )
                .push(caption(about.join(" · ")))
                .width(Length::Fill),
        )
        .into()
}

/// The torrents' part of "Add links": each torrent, then the choice of its
/// files when there is one
pub fn push<'a>(
    mut control: Column<'a, Message, cosmic::Theme, cosmic::Renderer>,
    app: &'a App,
    adding: &'a Adding,
) -> Column<'a, Message, cosmic::Theme, cosmic::Renderer> {
    let torrents = &adding.torrent;
    let ready = torrents.ready();
    for torrent in ready.iter().take(SHOWN) {
        control = control.push(preview(torrent));
    }
    if ready.len() > SHOWN {
        let more = ready.len() - SHOWN;
        control = control.push(caption(fill(
            tr_n("And {} more torrent.", "And {} more torrents.", more as u64),
            &more.to_string(),
        )));
    }
    if let Some(torrent) = torrents.choice() {
        let everything = fill(
            tr_n(
                "Everything: {} file",
                "Everything: {} files",
                torrent.count as u64,
            ),
            &torrent.count.to_string(),
        );
        control = control.push(style::choices_owned(
            vec![everything, tr("Choose the files").to_owned()],
            usize::from(torrents.choose),
            true,
            |at| Message::Torrent(TorrentMessage::Choose(at)),
        ));
        if torrents.choose {
            control = control.push(file_boxes(torrent, &torrents.ticked));
            if torrents.ticked.is_empty() {
                control = control.push(caption(tr("Tick the files to download.").to_owned()));
            }
        }
    } else if let [torrent] = ready.as_slice()
        && torrent.count > 1
    {
        control = control.push(caption(
            tr("Too many files to choose one by one: everything comes.").to_owned(),
        ));
    }
    let sends = app
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.settings.send && !snapshot.child);
    if sends && !ready.is_empty() {
        control = control.push(note(
            "dialog-information-symbolic",
            caption(
                tr("While it downloads, your computer also sends pieces to the others.").to_owned(),
            ),
        ));
    }
    control
}

/// The words under the summary: a parent's rule, "Not now"
pub fn notes<'a>(
    mut control: Column<'a, Message, cosmic::Theme, cosmic::Renderer>,
    adding: &Adding,
) -> Column<'a, Message, cosmic::Theme, cosmic::Renderer> {
    let torrents = &adding.torrent;
    if torrents.links.is_empty() {
        return control;
    }
    if torrents.off {
        control = control.push(note(
            "dialog-information-symbolic",
            caption(torrent_problem_words(Problem::Off).to_owned()),
        ));
    } else if torrents.declined {
        control = control.push(caption(tr("Torrents are left aside.").to_owned()));
    }
    control
}

/// One box per file, nothing ticked at first
fn file_boxes<'a>(torrent: &TorrentLook, ticked: &BTreeSet<usize>) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let space_xs = theme::spacing().space_xs;
    let mut list = widget::column::with_capacity(torrent.files.len());
    for (at, (name, size)) in torrent.files.iter().enumerate() {
        let on = ticked.contains(&at);
        let row = widget::row::with_capacity(3)
            .spacing(space_xs)
            .align_y(Alignment::Center)
            .push(
                widget::checkbox(on)
                    .on_toggle(move |on| Message::Torrent(TorrentMessage::Tick(at, on))),
            )
            .push(widget::text::body(name.clone()).width(Length::Fill))
            .push(style::dim_caption(units::size(*size)))
            .height(32);
        list = list.push(style::switch_row(
            row,
            name.clone(),
            Some(Message::Torrent(TorrentMessage::Tick(at, !on))),
        ));
    }
    widget::scrollable(list.padding([0, space_xs, 0, 0]))
        .height(208)
        .apply(widget::container)
        .padding([space_xxs, space_xs])
        .class(theme::Container::List)
        .into()
}

/// The torrents left aside, and why
pub fn aside(adding: &Adding) -> Vec<String> {
    adding
        .torrent
        .found
        .iter()
        .flatten()
        .filter(|torrent| !torrent.problem.is_empty())
        .map(|torrent| {
            let words = torrent_problem_words(Problem::from_word(&torrent.problem));
            format!("{}: {words}", label(&torrent.link))
        })
        .collect()
}

/// A torrent's link as the dialog names it: a magnet link's name, a
/// file's name, a site
fn label(link: &str) -> String {
    if torrent_list::is_magnet(link) {
        let name = torrent_list::magnet_name(link);
        return if name.is_empty() {
            tr("Torrent").to_owned()
        } else {
            name
        };
    }
    if let Some(name) = std::path::Path::new(link)
        .file_name()
        .filter(|_| link.starts_with('/'))
    {
        return name.to_string_lossy().into_owned();
    }
    site(link).to_owned()
}

/// The details of a line still under way: its files are asked for
pub fn details_opened(app: &mut App, id: u64) -> Task<Message> {
    app.torrent_files = None;
    let unfinished = app
        .line(id)
        .is_some_and(|line| line.item.torrent.is_some() && line.item.state.is_unfinished());
    if !unfinished {
        return Task::none();
    }
    Task::perform(
        client::ask(json!({ "do": "torrent_files", "id": id })),
        move |answer| cosmic::Action::App(Message::Torrent(TorrentMessage::Files(id, answer))),
    )
}

fn files_of(answer: &Value) -> Vec<TorrentFile> {
    answer
        .get("files")
        .and_then(Value::as_array)
        .map(|files| {
            files
                .iter()
                .map(|file| TorrentFile {
                    name: file
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_owned(),
                    size: file.get("size").and_then(Value::as_u64).unwrap_or(0),
                    chosen: file.get("chosen").and_then(Value::as_bool) == Some(true),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// "Files of this torrent" in the details: a box per file while it
/// downloads (one stays ticked)
pub fn details<'a>(app: &App, id: u64) -> Option<Element<'a, Message>> {
    let (shown, files) = app.torrent_files.as_ref()?;
    if *shown != id || files.len() < 2 {
        return None;
    }
    let last = files.iter().filter(|file| file.chosen).count() <= 1;
    let space_xxs = theme::spacing().space_xxs;
    let mut section = settings::section().title(tr("Files of this torrent"));
    for (at, file) in files.iter().enumerate() {
        let open = !(last && file.chosen);
        let row = settings::item_row(vec![
            widget::checkbox(file.chosen)
                .on_toggle_maybe(
                    open.then_some(move |on| Message::Torrent(TorrentMessage::Chosen(id, at, on))),
                )
                .into(),
            widget::text::body(file.name.clone())
                .wrapping(Wrapping::WordOrGlyph)
                .width(Length::Fill)
                .into(),
            style::dim_caption(units::size(file.size))
                .wrapping(Wrapping::None)
                .into(),
        ])
        .spacing(space_xxs);
        section = section.add(style::switch_row(
            row,
            file.name.clone(),
            open.then_some(Message::Torrent(TorrentMessage::Chosen(
                id,
                at,
                !file.chosen,
            ))),
        ));
    }
    Some(section.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(hash: &str, count: usize, size: Option<u64>) -> TorrentLook {
        TorrentLook {
            link: format!("magnet:?xt=urn:btih:{hash}"),
            hash: hash.to_owned(),
            name: "Atlas".to_owned(),
            size,
            folder: count > 1,
            files: (0..count).map(|at| (format!("{at}.pdf"), 100)).collect(),
            count,
            line: None,
            problem: String::new(),
        }
    }

    #[test]
    fn everything_or_the_files_chosen() {
        let mut torrents = Torrents {
            found: Some(vec![look("aa", 3, Some(300))]),
            ..Torrents::default()
        };
        assert_eq!(torrents.coming(), (3, 300, false));
        assert!(!torrents.holds_back());
        assert_eq!(
            torrents.requests(),
            [json!({ "do": "add_torrent", "hash": "aa" })]
        );
        // Choosing: nothing ticked holds Download back
        torrents.choose = true;
        assert!(torrents.holds_back());
        torrents.ticked.extend([0, 2]);
        assert_eq!(torrents.coming(), (2, 200, false));
        assert_eq!(
            torrents.requests(),
            [json!({ "do": "add_torrent", "hash": "aa", "files": [0, 2] })]
        );
        // Changed links: back to nothing
        torrents.edited();
        assert!(torrents.ready().is_empty() && torrents.ticked.is_empty() && !torrents.choose);
    }

    #[test]
    fn several_torrents_come_whole() {
        let mut magnet = look("bb", 0, None);
        magnet.files.clear();
        let mut broken = look("cc", 1, Some(1));
        broken.problem = "torrent".to_owned();
        let mut torrents = Torrents {
            found: Some(vec![look("aa", 3, Some(300)), magnet, broken]),
            choose: true,
            ..Torrents::default()
        };
        // No choice of files with two torrents, and a magnet link's size
        // comes later
        assert!(!torrents.holds_back());
        assert_eq!(torrents.coming(), (4, 300, true));
        assert_eq!(torrents.requests().len(), 2);
        torrents.found = Some(vec![look("dd", 1, Some(5))]);
        assert_eq!(torrents.coming(), (1, 5, false));
    }
}
