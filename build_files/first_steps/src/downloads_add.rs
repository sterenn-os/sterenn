// "Add links": the links pasted, what the engine found at them, then
// "Download". A link that opens a web page may hold a video: the video
// tool looks at the page (after one question, the first time, and once
// the tool is on the computer), and the dialog shows what it found.

use crate::downloads_add_torrent::{self as torrents, Torrents};
use crate::downloads_asks as asks;
use crate::downloads_client::{self as client, Looked, Page, Video};
use crate::downloads_words::{best_name, length, problem_words, quality_name};
use crate::{App, Dialog, Message};
use cosmic::app::Task;
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text_editor};
use cosmic::{Element, theme};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use sterenn_apps::downloads_list::{self as list, Problem, QUALITIES, VIDEO_TOOL_SIZE, site};
use sterenn_apps::failure::{self, Card};
use sterenn_apps::i18n::{fill, tr, tr_n};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    "Add links",
    "Paste one or more addresses, one per line. Files arrive in your Downloads folder.",
    "Paste an address to see what it holds.",
    "Looking at the links…",
    "Files: {} · {} in all",
    "{} free",
    "Starts once the connection to the site is back: {}",
    "And {} more link left aside.",
    "And {} more links left aside.",
    "{} link left aside: too many downloads are waiting. Try again once some have arrived.",
    "{} links left aside: too many downloads are waiting. Try again once some have arrived.",
    "Download",
    "Looking for a video on this page…",
    "Getting the video tool, this first time only: {} of {}",
    "The video tool could not be fetched. Try again later.",
    "Save videos from web pages?",
    // {} is the tool's size ("46 MB")
    "Downloads can save the video of a web page, to watch it later without a connection. For that it uses a free tool, yt-dlp, fetched from its project the first time ({}).",
    "Some sites forbid saving their videos. Only save videos you have the right to keep.",
    "Not now",
    "Continue",
    "Video",
    "This video only",
    "The whole list: {} video",
    "The whole list: {} videos",
    "In the list “{}”",
    "And {} more video.",
    "And {} more videos.",
    "{} video",
    "{} videos",
    "Videos: {}",
    "About {}",
    "about {} in all",
    "{} in all",
    "They download one after the other.",
];

/// The links field, focused when the dialog opens
pub const LINKS: &str = "downloads-links";
/// A probe's word for a site out of reach (no connection, or it does not
/// answer)
pub const OFFLINE: &str = "offline";
/// The links left aside named one by one, then counted
const SHOWN_ASIDE: usize = 3;
/// The videos shown with their picture, then counted
const SHOWN_VIDEOS: usize = 3;
/// What the system keeps free beyond what arrives
const ROOM: u64 = 200_000_000;
/// Looking at pages waits for their sites
const LOOK_WAIT: Duration = Duration::from_secs(150);
/// Fetching the video tool, on a slow connection
pub const FETCH_WAIT: Duration = Duration::from_secs(3600);

/// "Add links" while it is open
pub struct Adding {
    pub links: text_editor::Content<cosmic::Renderer>,
    /// Another number at each change of the text: only the last look counts
    pub typed: u64,
    pub looked: Option<Vec<Looked>>,
    pub looking: bool,
    /// What the pages hold, once the video tool looked at them
    pub videos: Option<Vec<Video>>,
    pub video_looking: bool,
    /// The video tool is fetched first (the first time on this computer)
    pub fetching: bool,
    pub fetch_failed: bool,
    /// "Not now" to the question: the pages stay aside
    pub declined: bool,
    /// The whole list rather than the video alone
    pub whole: bool,
    /// Only the sound, and the quality (list::QUALITIES) of the picture
    pub sound: bool,
    pub quality: usize,
    /// The qualities offered (list::QUALITIES), and their names
    offered: Vec<usize>,
    labels: Vec<String>,
    /// The torrents among the links (downloads_add_torrent.rs)
    pub torrent: Torrents,
    /// "Always ask where to save files": the folder picked here, and whether
    /// the last one picked was refused (downloads_folder.rs)
    pub folder: Option<PathBuf>,
    pub folder_refused: bool,
}

#[derive(Clone, Debug)]
pub enum VideoMessage {
    /// What the pages hold (the look's number)
    Looked(u64, Result<Value, String>),
    /// The video tool arrived, or not
    Fetched(u64, Result<Value, String>),
    /// The question: Continue, or Not now
    Answer(bool),
    Whole(usize),
    Sound(usize),
    Quality(usize),
}

/// A video to add, once the person decided about the ones already here
#[derive(Clone, Debug)]
pub struct VideoAdd {
    pub request: Value,
    pub duplicate: Option<PathBuf>,
}

impl Adding {
    fn new(text: &str, settings: list::Settings) -> Adding {
        Adding {
            links: text_editor::Content::with_text(text),
            typed: next_look(),
            looked: None,
            looking: false,
            videos: None,
            video_looking: false,
            fetching: false,
            fetch_failed: false,
            declined: false,
            whole: false,
            sound: settings.sound,
            quality: settings.quality,
            offered: Vec::new(),
            labels: Vec::new(),
            torrent: Torrents::default(),
            folder: None,
            folder_refused: false,
        }
    }

    /// The links that open a web page: where a video may be
    fn pages(&self) -> Vec<String> {
        self.looked
            .iter()
            .flatten()
            .filter(|look| look.problem == "page")
            .map(|look| look.link.clone())
            .collect()
    }

    /// The files to download (a site out of reach right now is still
    /// added: the engine waits for the connection)
    fn files(&self) -> Vec<&Looked> {
        self.looked
            .iter()
            .flatten()
            .filter(|look| look.problem.is_empty() || look.problem == OFFLINE)
            .collect()
    }

    /// The videos found, ready to save
    fn found(&self) -> Vec<&Video> {
        self.videos
            .iter()
            .flatten()
            .filter(|video| video.problem.is_empty() && !video.absent)
            .collect()
    }

    /// The video alone or its whole list: one video, from a page of the
    /// list other than the list's own
    fn list_choice(&self) -> Option<&Video> {
        match self.found().as_slice() {
            [video] if video.list.is_some() && !video.list_only => Some(video),
            _ => None,
        }
    }

    fn whole_list(&self, video: &Video) -> bool {
        video.list.is_some() && (video.list_only || (self.whole && self.list_choice().is_some()))
    }

    /// The qualities offered: "Best available" only beyond Full HD
    fn offer(&mut self) {
        let top = self.found().iter().filter_map(|video| video.top).max();
        self.offered = match top {
            Some(top) if top > 1080 => vec![0, 1, 2, 3],
            _ => vec![1, 2, 3],
        };
        self.labels = self
            .offered
            .iter()
            .map(|&at| match (at, top) {
                (0, Some(top)) => best_name(top),
                _ => quality_name(QUALITIES[at]).to_owned(),
            })
            .collect();
        if !self.offered.contains(&self.quality) {
            self.quality = 1;
        }
    }
}

/// Opens "Add links" with what is already there, and looks at it
pub fn open(app: &mut App, text: &str) -> Task<Message> {
    if !app.allowed() {
        return Task::none();
    }
    let links = client::links_in(text);
    let settings = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings)
        .unwrap_or_default();
    let adding = Box::new(Adding::new(&links.join("\n"), settings));
    let typed = adding.typed;
    app.dialog = Some(Dialog::Add(adding));
    let focus = cosmic::iced::widget::operation::focus(widget::Id::new(LINKS));
    if links.is_empty() {
        focus
    } else {
        Task::batch([focus, look_soon(typed)])
    }
}

/// Never the same number twice: what a closed dialog had asked for does
/// not land in the next one
fn next_look() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Looks at the links once the typing stops
fn look_soon(typed: u64) -> Task<Message> {
    Task::perform(tokio::time::sleep(Duration::from_millis(600)), move |()| {
        cosmic::Action::App(Message::Look(typed))
    })
}

/// Puts a question in front of the dialog. Only the dialog itself steps
/// aside: an answer that arrives while a question is already there leaves
/// it as it is (taking it would close the dialog and what was typed).
pub(crate) fn ask_over(app: &mut App, question: fn(Box<Adding>) -> Dialog) {
    step_aside(&mut app.dialog, question);
}

fn step_aside(dialog: &mut Option<Dialog>, question: fn(Box<Adding>) -> Dialog) {
    if matches!(dialog, Some(Dialog::Add(_)))
        && let Some(Dialog::Add(adding)) = dialog.take()
    {
        *dialog = Some(question(adding));
    }
}

/// The dialog's links and what was found, also while a question is
/// asked in front of it
pub(crate) fn adding(app: &mut App, at: Option<u64>) -> Option<&mut Adding> {
    match &mut app.dialog {
        Some(
            Dialog::Add(adding)
            | Dialog::Videos(Some(adding))
            | Dialog::Torrents(Some(adding))
            | Dialog::Duplicate { adding, .. },
        ) if at.is_none_or(|at| adding.typed == at) => Some(adding),
        _ => None,
    }
}

pub fn update(app: &mut App, message: Message) -> Task<Message> {
    match message {
        Message::Edit(action) => {
            let Some(adding) = adding(app, None) else {
                return Task::none();
            };
            let edits = action.is_edit();
            adding.links.perform(action);
            if edits {
                adding.typed = next_look();
                adding.looked = None;
                adding.videos = None;
                adding.video_looking = false;
                adding.fetching = false;
                adding.fetch_failed = false;
                adding.torrent.edited();
                return look_soon(adding.typed);
            }
        }
        Message::Look(at) => {
            let Some(adding) = adding(app, Some(at)) else {
                return Task::none();
            };
            let (torrent_links, found): (Vec<String>, Vec<String>) =
                client::links_in(&adding.links.text())
                    .into_iter()
                    .partition(|link| client::is_torrent(link));
            adding.torrent.links = torrent_links;
            let access = torrents::access(app);
            let Some(adding) = self::adding(app, Some(at)) else {
                return Task::none();
            };
            // Torrents, the first time: the question comes before any look
            if torrents::ask_first(adding, access) {
                ask_over(app, |adding| Dialog::Torrents(Some(adding)));
                return Task::none();
            }
            let torrent_look = torrents::look(adding, access);
            if found.is_empty() {
                adding.looked = Some(Vec::new());
                return torrent_look.unwrap_or_else(Task::none);
            }
            adding.looking = true;
            let look = Task::perform(
                asks::ask_links(json!({ "do": "look", "links": found }), client::WAIT),
                move |answer| {
                    cosmic::Action::App(Message::Looked(
                        at,
                        answer.map(|answer| Looked::read(&answer)),
                    ))
                },
            );
            return Task::batch([look].into_iter().chain(torrent_look));
        }
        Message::Looked(at, result) => {
            let Some(adding) = adding(app, Some(at)) else {
                return Task::none();
            };
            adding.looking = false;
            match result {
                Ok(found) => {
                    adding.looked = Some(found);
                    return look_videos(app, at);
                }
                Err(error) => app.failed(&error),
            }
        }
        Message::Download => return download(app),
        Message::ShowDuplicate => {
            let Some(Dialog::Duplicate {
                looked,
                videos,
                torrents,
                ..
            }) = &app.dialog
            else {
                return Task::none();
            };
            let shown = looked
                .iter()
                .find_map(|look| look.duplicate.clone())
                .or_else(|| videos.iter().find_map(|video| video.duplicate.clone()));
            if let Some(path) = shown {
                list::show_in_folder(&path);
            }
            // The others come all the same
            let files = looked
                .iter()
                .filter(|look| look.duplicate.is_none())
                .map(|look| look.link.clone())
                .collect();
            let videos = videos
                .iter()
                .filter(|video| video.duplicate.is_none())
                .cloned()
                .collect();
            let torrents = torrents.clone();
            return add(app, files, videos, torrents);
        }
        Message::DownloadAgain => {
            let Some(Dialog::Duplicate {
                looked,
                videos,
                torrents,
                ..
            }) = &app.dialog
            else {
                return Task::none();
            };
            let files = looked.iter().map(|look| look.link.clone()).collect();
            let (videos, torrents) = (videos.clone(), torrents.clone());
            return add(app, files, videos, torrents);
        }
        Message::Video(message) => return video(app, message),
        _ => {}
    }
    Task::none()
}

/// The pages' videos: asked about once, then looked at
fn look_videos(app: &mut App, at: u64) -> Task<Message> {
    let (off, allowed) = app.snapshot.as_ref().map_or((false, false), |snapshot| {
        (snapshot.videos_off, snapshot.settings.videos)
    });
    let Some(adding) = adding(app, Some(at)) else {
        return Task::none();
    };
    let pages = adding.pages();
    if pages.is_empty() || off || adding.declined {
        return Task::none();
    }
    if allowed {
        adding.video_looking = true;
        return look_at(at, pages);
    }
    // The question, then back to the dialog
    ask_over(app, |adding| Dialog::Videos(Some(adding)));
    Task::none()
}

fn look_at(at: u64, pages: Vec<String>) -> Task<Message> {
    Task::perform(
        asks::ask_links(json!({ "do": "video", "links": pages }), LOOK_WAIT),
        move |answer| cosmic::Action::App(Message::Video(VideoMessage::Looked(at, answer))),
    )
}

/// Says yes to videos, then fetches the tool (from Settings)
pub fn yes_then_tool() -> Task<Message> {
    Task::perform(
        async {
            client::ask(json!({ "do": "set", "videos": true })).await?;
            client::ask_waiting(json!({ "do": "tool", "why": "get" }), FETCH_WAIT).await
        },
        |answer| cosmic::Action::App(Message::Answered(answer)),
    )
}

fn video(app: &mut App, message: VideoMessage) -> Task<Message> {
    if let VideoMessage::Answer(yes) = message {
        let Some(Dialog::Videos(adding)) = app.dialog.take() else {
            return Task::none();
        };
        return match (yes, adding) {
            (true, Some(mut adding)) => {
                adding.video_looking = true;
                let (at, pages) = (adding.typed, adding.pages());
                app.dialog = Some(Dialog::Add(adding));
                Task::perform(
                    async move {
                        client::ask(json!({ "do": "set", "videos": true })).await?;
                        asks::ask_links(json!({ "do": "video", "links": pages }), LOOK_WAIT).await
                    },
                    move |answer| {
                        cosmic::Action::App(Message::Video(VideoMessage::Looked(at, answer)))
                    },
                )
            }
            (true, None) => yes_then_tool(),
            (false, Some(mut adding)) => {
                adding.declined = true;
                app.dialog = Some(Dialog::Add(adding));
                Task::none()
            }
            (false, None) => Task::none(),
        };
    }
    let at = match &message {
        VideoMessage::Looked(at, _) | VideoMessage::Fetched(at, _) => Some(*at),
        _ => None,
    };
    let Some(adding) = adding(app, at) else {
        return Task::none();
    };
    match message {
        VideoMessage::Looked(at, Ok(answer)) => {
            adding.video_looking = false;
            if answer.get("ask").and_then(Value::as_bool) == Some(true) {
                adding.declined = false;
                ask_over(app, |adding| Dialog::Videos(Some(adding)));
                return Task::none();
            }
            let videos = Video::read(&answer);
            if videos.iter().any(|video| video.absent) && !adding.fetch_failed {
                adding.fetching = true;
                return Task::perform(
                    client::ask_waiting(json!({ "do": "tool", "why": "get" }), FETCH_WAIT),
                    move |answer| {
                        cosmic::Action::App(Message::Video(VideoMessage::Fetched(at, answer)))
                    },
                );
            }
            adding.videos = Some(videos);
            adding.offer();
        }
        VideoMessage::Looked(_, Err(error)) => {
            adding.video_looking = false;
            app.failed(&error);
        }
        VideoMessage::Fetched(at, answer) => {
            adding.fetching = false;
            let got = answer.is_ok_and(|answer| answer.get("ok") == Some(&Value::Bool(true)));
            if got {
                adding.video_looking = true;
                return look_at(at, adding.pages());
            }
            adding.fetch_failed = true;
            adding.videos = Some(Vec::new());
        }
        VideoMessage::Whole(at) => adding.whole = at == 1,
        VideoMessage::Sound(at) => adding.sound = at == 1,
        VideoMessage::Quality(at) => {
            adding.quality = adding.offered.get(at).copied().unwrap_or(1);
        }
        VideoMessage::Answer(_) => {}
    }
    Task::none()
}

/// "Download": the files and videos already here ask first
fn download(app: &mut App) -> Task<Message> {
    let Some(Dialog::Add(adding)) = &app.dialog else {
        return Task::none();
    };
    let files: Vec<Looked> = adding.files().into_iter().cloned().collect();
    let videos: Vec<VideoAdd> = adding
        .found()
        .into_iter()
        .map(|video| {
            let whole = adding.whole_list(video);
            VideoAdd {
                request: json!({
                    "do": "add_video",
                    "link": video.link,
                    "whole": whole,
                    "quality": QUALITIES[adding.quality],
                    "sound": adding.sound,
                }),
                duplicate: video.duplicate.clone().filter(|_| !whole),
            }
        })
        .collect();
    let torrents = adding.torrent.requests();
    app.add_folder = crate::downloads_folder::add_folder(app, adding.folder.as_deref());
    if files.iter().any(|look| look.duplicate.is_some())
        || videos.iter().any(|video| video.duplicate.is_some())
    {
        if let Some(Dialog::Add(adding)) = app.dialog.take() {
            app.dialog = Some(Dialog::Duplicate {
                looked: files,
                videos,
                torrents,
                adding,
            });
        }
        return Task::none();
    }
    let files = files.into_iter().map(|look| look.link).collect();
    add(app, files, videos, torrents)
}

fn add(
    app: &mut App,
    files: Vec<String>,
    videos: Vec<VideoAdd>,
    torrents: Vec<Value>,
) -> Task<Message> {
    app.dialog = None;
    if files.is_empty() && videos.is_empty() && torrents.is_empty() {
        return Task::none();
    }
    // Back to the list, where the new lines show
    app.query.clear();
    app.select(Page::All);
    // Where they go, when Add links asked
    let folder = app.add_folder.take();
    let placed = |mut request: Value| {
        if let (Some(folder), Some(request)) = (&folder, request.as_object_mut()) {
            request.insert("folder".into(), json!(folder));
        }
        request
    };
    let mut asks = Vec::with_capacity(videos.len() + 1);
    if !files.is_empty() {
        asks.extend(asks::parts(&json!({ "do": "add", "links": files })));
    }
    asks.extend(videos.into_iter().map(|video| video.request));
    asks.extend(torrents);
    let asks = asks.into_iter().map(placed).collect();
    Task::perform(asks::add_all(asks, client::WAIT), |(left, failed)| {
        cosmic::Action::App(Message::Added(left, failed))
    })
}

/// The links that the list had no room for, or that the engine did not get
/// (`failed`): said, and there again with "Try again"
pub fn left_aside(app: &mut App, links: &[String], failed: Option<&str>) {
    let reason = match failed {
        Some(error) if links.is_empty() => return app.failed(error),
        None if links.is_empty() => return,
        Some(error) => {
            eprintln!("Downloads: {error}");
            if error == asks::REFUSED {
                problem_words(Problem::Other, false).to_owned()
            } else {
                tr("The downloads could not be reached.").to_owned()
            }
        }
        None => fill(
            tr_n(
                "{} link left aside: too many downloads are waiting. Try again once some have arrived.",
                "{} links left aside: too many downloads are waiting. Try again once some have arrived.",
                links.len() as u64,
            ),
            &links.len().to_string(),
        ),
    };
    app.cards.push(Card::new(
        tr("Add links"),
        failure::known(reason),
        Message::AddLinks(links.join("\n")),
    ));
}

pub(crate) fn caption<'a>(words: String) -> Element<'a, Message> {
    style::dim_caption(words).wrapping(Wrapping::Word).into()
}

pub(crate) fn warning<'a>(words: String) -> Element<'a, Message> {
    style::caption(words)
        .wrapping(Wrapping::Word)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .into()
}

/// A line of the dialog with a small symbol before its words
pub(crate) fn note<'a>(icon: &'static str, words: Element<'a, Message>) -> Element<'a, Message> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(icon_or_tick(icon))
        .push(words)
        .width(Length::Fill)
        .into()
}

fn icon_or_tick<'a>(icon: &'static str) -> Element<'a, Message> {
    if icon.is_empty() {
        style::done_tick()
    } else {
        widget::icon::from_name(icon).size(16).into()
    }
}

/// Picture and sound or sound only, then how sharp the picture (its
/// choices say it: "Full HD (1080p)")
fn what<'a>(adding: &Adding) -> Element<'a, Message> {
    let picked = adding
        .offered
        .iter()
        .position(|&at| at == adding.quality)
        .unwrap_or(0);
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .push(style::choices(
            &[tr("Video"), tr("Sound only")],
            usize::from(adding.sound),
            |at| Message::Video(VideoMessage::Sound(at)),
        ))
        .push(style::choices_owned(
            adding.labels.clone(),
            picked,
            !adding.sound,
            |at| Message::Video(VideoMessage::Quality(at)),
        ))
        .into()
}

/// What will arrive, how large, and the room left: the words, and the
/// size when it is known
fn summary(adding: &Adding, free: u64) -> (String, u64) {
    let files = adding.files();
    let found = adding.found();
    // A torrent's files count with the others. A magnet link's size may
    // come only once it downloads
    let (torrent_files, torrent_size, size_later) = adding.torrent.coming();
    let files_count = files.len() + torrent_files;
    let files_size: u64 = files.iter().filter_map(|look| look.size).sum::<u64>() + torrent_size;
    let size_unknown = files.iter().any(|look| look.size.is_none());
    let mut parts = Vec::new();
    let mut size = files_size;
    if found.is_empty() {
        if size_unknown || files_size == 0 && !size_later {
            parts.push(fill(tr("Files: {}"), &files_count.to_string()));
        } else if !size_later {
            parts.push(
                tr("Files: {} · {} in all")
                    .replacen("{}", &files_count.to_string(), 1)
                    .replacen("{}", &units::size(files_size), 1),
            );
        }
    } else {
        let shown = if adding.sound { 4 } else { adding.quality };
        let lists: Vec<&Video> = found
            .iter()
            .copied()
            .filter(|video| adding.whole_list(video))
            .collect();
        let count: usize = found
            .iter()
            .map(|video| match &video.list {
                Some(list) if adding.whole_list(video) => list.count,
                _ => 1,
            })
            .sum();
        let sizes: Vec<Option<u64>> = found
            .iter()
            .filter(|video| !adding.whole_list(video))
            .map(|video| video.sizes.get(shown).copied().flatten())
            .collect();
        size += sizes.iter().flatten().sum::<u64>();
        // A total that leaves out a video says less than nothing
        let unknown = sizes.contains(&None) || size_later;
        match (files_count == 0, found.as_slice(), lists.first()) {
            // A list: how many videos, how long in all
            (true, [_], Some(video)) => {
                parts.push(fill(
                    tr_n("{} video", "{} videos", count as u64),
                    &count.to_string(),
                ));
                let length_in_all = video.list.as_ref().and_then(|list| list.duration);
                parts.extend(length_in_all.map(|seconds| fill(tr("{} in all"), &length(seconds))));
            }
            (true, [_], None) if size > 0 => parts.push(fill(tr("About {}"), &units::size(size))),
            (true, [_], None) => {}
            _ => {
                parts.push(fill(tr("Videos: {}"), &count.to_string()));
                if files_count > 0 {
                    parts.push(fill(tr("Files: {}"), &files_count.to_string()));
                }
                if size > 0 && lists.is_empty() && !unknown {
                    parts.push(fill(tr("about {} in all"), &units::size(size)));
                }
            }
        }
    }
    if free > 0 {
        parts.push(fill(tr("{} free"), &units::size(free)));
    }
    (parts.join(" · "), size)
}

/// The links left aside, and why: a file's reason, or a page's
fn aside(app: &App, adding: &Adding) -> Vec<String> {
    let off = app
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.videos_off);
    let mut aside: Vec<String> = adding
        .looked
        .iter()
        .flatten()
        .filter(|look| !look.problem.is_empty() && look.problem != OFFLINE)
        // A page waits for its video, or is said once for all below
        .filter(|look| look.problem != "page" || (adding.declined && !off))
        .map(|look| {
            let words = problem_words(Problem::from_word(&look.problem), false);
            format!("{}: {words}", site(&look.link))
        })
        .collect();
    aside.extend(
        adding
            .videos
            .iter()
            .flatten()
            .filter(|video| !video.problem.is_empty())
            .map(|video| {
                let words = problem_words(Problem::from_word(&video.problem), true);
                format!("{}: {words}", site(&video.link))
            }),
    );
    aside
}

/// "Add links": a field of several lines, and what the links are once the
/// engine looked at them: how many files and videos, how large, left aside
/// what cannot come
/// The least height of what the links hold, under the field
const RESULTS: f32 = 56.0;

pub fn dialog<'a>(app: &'a App, adding: &'a Adding) -> Element<'a, Message> {
    let space_xs = theme::spacing().space_xs;
    let off = app
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.videos_off);
    let found = adding.found();
    let files = adding.files();
    let pages = !adding.pages().is_empty();
    // Room for a video's picture when there is no file to list
    let height = if pages && files.is_empty() { 64 } else { 112 };
    let field = style::text_area(&adding.links)
        .id(widget::Id::new(LINKS))
        .on_action(Message::Edit)
        .height(height);
    // What the links hold, under the field
    let mut control = widget::column::with_capacity(12).spacing(space_xs);
    let busy = adding.looking || adding.video_looking || adding.fetching || adding.torrent.looking;
    if adding.links.text().trim().is_empty() {
        control = control.push(caption(
            tr("Paste an address to see what it holds.").to_owned(),
        ));
    } else if adding.looking {
        control = control.push(caption(tr("Looking at the links…").to_owned()));
    } else if adding.fetching {
        let tool = app
            .snapshot
            .as_ref()
            .map(|snapshot| snapshot.tool.clone())
            .unwrap_or_default();
        let total = if tool.total > 0 {
            tool.total
        } else {
            VIDEO_TOOL_SIZE
        };
        control = control
            .push(caption(
                tr("Getting the video tool, this first time only: {} of {}")
                    .replacen("{}", &units::size(tool.got), 1)
                    .replacen("{}", &units::size(total), 1),
            ))
            .push(
                widget::progress_bar::determinate_linear(
                    (tool.got as f32 / total as f32).clamp(0.0, 1.0),
                )
                .width(Length::Fill)
                .girth(4),
            );
    } else if adding.video_looking {
        control = control.push(caption(tr("Looking for a video on this page…").to_owned()));
    } else if adding.torrent.looking {
        control = control.push(caption(tr("Looking for the list of files…").to_owned()));
    }
    if !busy && adding.looked.is_some() {
        for video in found.iter().take(SHOWN_VIDEOS) {
            control = control.push(crate::downloads_add_video::preview(video));
        }
        if found.len() > SHOWN_VIDEOS {
            let more = found.len() - SHOWN_VIDEOS;
            control = control.push(caption(fill(
                tr_n("And {} more video.", "And {} more videos.", more as u64),
                &more.to_string(),
            )));
        }
        if let Some(video) = adding.list_choice() {
            let count = video.list.as_ref().map_or(0, |list| list.count);
            let whole = fill(
                tr_n(
                    "The whole list: {} video",
                    "The whole list: {} videos",
                    count as u64,
                ),
                &count.to_string(),
            );
            control = control.push(style::choices_owned(
                vec![tr("This video only").to_owned(), whole],
                usize::from(adding.whole),
                true,
                |at| Message::Video(VideoMessage::Whole(at)),
            ));
        }
        if !found.is_empty() {
            control = control.push(what(adding));
        }
        control = torrents::push(control, app, adding);
        let torrents_come = !adding.torrent.ready().is_empty() && !adding.torrent.holds_back();
        if !files.is_empty() || !found.is_empty() || torrents_come {
            let free = app.snapshot.as_ref().map_or(0, |snapshot| snapshot.free);
            let (words, size) = summary(adding, free);
            control = control.push(note("", caption(words)));
            if free > 0 && size + ROOM > free {
                control = control.push(warning(fill(
                    tr("Not enough room on this computer: {} missing."),
                    &units::size(size + ROOM - free),
                )));
            }
            if found.iter().any(|video| adding.whole_list(video)) {
                control =
                    control.push(caption(tr("They download one after the other.").to_owned()));
            }
        }
        let waits: Vec<&str> = files
            .iter()
            .filter(|look| look.problem == OFFLINE)
            .map(|look| site(&look.link))
            .collect();
        if !waits.is_empty() {
            control = control.push(caption(fill(
                tr("Starts once the connection to the site is back: {}"),
                &waits.join(", "),
            )));
        }
        if pages && off {
            control = control.push(note(
                "dialog-information-symbolic",
                caption(problem_words(Problem::Off, true).to_owned()),
            ));
        }
        control = torrents::notes(control, adding);
        if pages && adding.fetch_failed {
            control = control.push(warning(
                tr("The video tool could not be fetched. Try again later.").to_owned(),
            ));
        }
        let mut aside = aside(app, adding);
        aside.extend(torrents::aside(adding));
        for words in aside.iter().take(SHOWN_ASIDE) {
            control = control.push(warning(words.clone()));
        }
        if aside.len() > SHOWN_ASIDE {
            let more = aside.len() - SHOWN_ASIDE;
            control = control.push(warning(fill(
                tr_n(
                    "And {} more link left aside.",
                    "And {} more links left aside.",
                    more as u64,
                ),
                &more.to_string(),
            )));
        }
    }
    let torrents = !adding.torrent.ready().is_empty();
    let ready = !busy
        && (!files.is_empty() || !found.is_empty() || torrents)
        && !adding.torrent.holds_back();
    widget::dialog()
        .title(tr("Add links"))
        .body(crate::downloads_folder::add_body(app))
        .control(
            widget::column::with_capacity(3)
                .spacing(space_xs)
                .push(field)
                // (room kept for a file's line and a warning: the dialog
                // does not jump as the links are looked at)
                .push(
                    widget::row::with_capacity(2)
                        .push(widget::Space::new().height(RESULTS))
                        .push(control.width(Length::Fill)),
                )
                .push_maybe(crate::downloads_folder::add_row(
                    app,
                    adding.folder.as_deref(),
                    adding.folder_refused,
                )),
        )
        .primary_action(
            widget::button::suggested(tr("Download"))
                .on_press_maybe(ready.then_some(Message::Download)),
        )
        .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::CloseDialog))
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_answer_leaves_the_question_in_front() {
        let adding = Box::new(Adding::new(
            "magnet:?xt=urn:btih:0",
            list::Settings::default(),
        ));
        let mut dialog = Some(Dialog::Add(adding));
        step_aside(&mut dialog, |adding| Dialog::Torrents(Some(adding)));
        assert!(matches!(dialog, Some(Dialog::Torrents(Some(_)))));
        // (the look of another link answers while the question is there)
        step_aside(&mut dialog, |adding| Dialog::Videos(Some(adding)));
        assert!(matches!(dialog, Some(Dialog::Torrents(Some(_)))));
    }
}
