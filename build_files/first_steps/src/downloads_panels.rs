//! The Downloads window's quieter panels: Settings, a file's Details and
//! the explanation shown before the first download

use crate::downloads_add_torrent;
use crate::downloads_add_video::tool_size;
use crate::downloads_client::{self as client, Line};
use crate::downloads_view::{caption, frame, item_name, warning_caption};
use crate::downloads_words::{arrived, checked, length, quality_name, version_spoken};
use crate::{Act, App, Message};
use cosmic::iced::Length;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::downloads_browser_list as browser_list;
use sterenn_apps::downloads_list::{self as list, State};
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::{style, units};

/// A row that explains: its symbol, what, how
pub(crate) fn explains<'a>(
    icon: &'static str,
    title: &'static str,
    about: &'static str,
) -> Element<'a, Message> {
    let lines = widget::column::with_capacity(2)
        .spacing(2)
        .push(style::row_title(tr(title)))
        .push(caption(tr(about)))
        .width(Length::Fill);
    settings::item_row(vec![style::symbol(icon, 24).into(), lines.into()])
        .spacing(theme::spacing().space_s)
        .into()
}

/// How a web page's video gets here (not on an account where a parent
/// did not allow it)
fn video_row<'a>(app: &App) -> Option<Element<'a, Message>> {
    let off = app
        .snapshot
        .as_ref()
        .is_some_and(|snapshot| snapshot.videos_off);
    (!off).then(|| {
        explains(
            "video-x-generic-symbolic",
            "The video of a web page",
            "Paste the address of its page in Add links…: the video arrives here, or only its sound.",
        )
    })
}

/// The Videos page before the first video
pub fn no_videos(app: &App) -> Element<'_, Message> {
    let mut column = widget::column::with_capacity(2)
        .spacing(theme::spacing().space_m)
        .push(caption(tr("No files of this kind yet.")));
    if let Some(row) = video_row(app) {
        column = column.push(settings::section().add(row));
    }
    column.into()
}

/// The list before the first download: how files get here
pub fn first_time(app: &App) -> Element<'_, Message> {
    let paste = widget::row::with_capacity(3)
        .spacing(3)
        .align_y(cosmic::iced::Alignment::Center)
        .push(style::keycap("Ctrl"))
        .push(style::between_keys("+"))
        .push(style::keycap("V"));
    let mut section = settings::section()
        .title(tr("How files get here"))
        .add(
            settings::item_row(vec![
                style::symbol("list-add-symbolic", 24).into(),
                widget::column::with_capacity(2)
                    .spacing(2)
                    .push(style::row_title(tr("A link from elsewhere")))
                    .push(caption(tr(
                        "Use Add links…, paste one, or drop one on this window.",
                    )))
                    .width(Length::Fill)
                    .into(),
                paste.into(),
            ])
            .spacing(theme::spacing().space_s),
        )
        .add(explains(
            "web-browser-symbolic",
            "From a browser",
            "Connect it in Browsers: what it downloads then shows here too.",
        ));
    if let Some(row) = video_row(app) {
        section = section.add(row);
    }
    section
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
pub(crate) fn switch<'a>(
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
    let content = widget::column::with_capacity(4)
        .spacing(theme::spacing().space_m)
        .push(crate::downloads_folder::section(app))
        .push(how)
        .push_maybe(videos_and_torrents(app, settings.send))
        .push(list);
    frame(
        "preferences-system-symbolic",
        tr("Settings").to_owned(),
        tr("How downloads are handled. Nothing technical to set.").to_owned(),
        None,
        content.into(),
    )
}

/// The video tool, and whether torrents also send pieces (an adult's
/// choice: never on a child's account)
fn videos_and_torrents<'a>(app: &App, send: bool) -> Option<Element<'a, Message>> {
    let snapshot = app.snapshot.as_ref()?;
    let video_tool = video_tool(app);
    let sends = (!snapshot.child && !snapshot.torrents_off).then(|| {
        switch(
            "Also send torrent pieces",
            send,
            "On: while a torrent downloads, your computer also sends pieces of it to other people on the internet, never afterwards.",
            "Off (recommended): it sends nothing.",
            Message::Send,
        )
    });
    if video_tool.is_none() && sends.is_none() {
        return None;
    }
    let title = if sends.is_some() {
        "Videos and torrents"
    } else {
        "Videos from web pages"
    };
    let mut section = settings::section().title(tr(title));
    if let Some(row) = video_tool {
        section = section.add(row);
    }
    if let Some(row) = sends {
        section = section.add(row);
    }
    Some(section.into())
}

/// The video tool: its version and last check, or how far it came
fn video_tool<'a>(app: &App) -> Option<Element<'a, Message>> {
    let snapshot = app.snapshot.as_ref()?;
    if snapshot.videos_off {
        return None;
    }
    let tool = &snapshot.tool;
    let busy = tool.busy || tool.fetching;
    let mut lines = widget::column::with_capacity(4)
        .spacing(2)
        .push(style::row_title(tr("Video tool (yt-dlp)")))
        .width(Length::Fill);
    if tool.fetching {
        let total = if tool.total > 0 {
            tool.total
        } else {
            list::VIDEO_TOOL_SIZE
        };
        let words = if tool.here {
            tr("Updating the video tool: {} of {}")
        } else {
            tr("Getting the video tool, this first time only: {} of {}")
        };
        lines = lines
            .push(caption(
                words.replacen("{}", &units::size(tool.got), 1).replacen(
                    "{}",
                    &units::size(total),
                    1,
                ),
            ))
            .push(
                widget::progress_bar::determinate_linear(
                    (tool.got as f32 / total as f32).clamp(0.0, 1.0),
                )
                .width(Length::Fill)
                .girth(4),
            );
    } else if busy {
        lines = lines.push(caption(tr("Checking…")));
    } else if tool.here {
        let mut about: Vec<String> = version_spoken(&tool.version)
            .map(|day| fill(tr("Version of {}"), &day))
            .into_iter()
            .collect();
        if tool.checked > 0 {
            about.push(checked(app, tool.checked));
        }
        lines = lines.push(caption(about.join(" · "))).push(caption(tr(
            "It updates by itself when you save a video: sites change often.",
        )));
    } else {
        lines = lines
            .push(caption(tr("Not on this computer yet.")))
            .push(caption(fill(
                tr("Downloads fetches it the first time you save a video ({})."),
                &tool_size(),
            )));
    }
    if tool.failed && !busy {
        lines = lines.push(warning_caption(if tool.here {
            tr("The last check failed. It tries again by itself.")
        } else {
            tr("The video tool could not be fetched. Try again later.")
        }));
    }
    let (label, why) = if tool.here {
        ("Check now", "now")
    } else {
        ("Get it now", "get")
    };
    let button =
        widget::button::standard(tr(label)).on_press_maybe((!busy).then_some(Message::Tool(why)));
    Some(
        settings::item_row(vec![lines.into(), button.into()])
            .spacing(theme::spacing().space_s)
            .into(),
    )
}

/// The Browsers page: a tile for each browser installed, connected or to
/// connect (a press opens our extension's page in it), a line on what to do
/// next, and whether their large files and private windows' come here
pub fn browsers_page(app: &App) -> Element<'_, Message> {
    let settings = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.settings)
        .unwrap_or_default();
    let shown: Vec<&client::Seen> = app
        .snapshot
        .as_ref()
        .map(|snapshot| snapshot.browsers.iter().filter(|seen| seen.shown).collect())
        .unwrap_or_default();
    // Connected, but kept out of private windows while they should come
    let closed: Vec<&str> = shown
        .iter()
        .filter(|seen| settings.private && seen.connected && !seen.private)
        .map(|seen| browser_list::browser_name(&seen.id))
        .collect();
    let content = widget::column::with_capacity(2)
        .spacing(theme::spacing().space_m)
        .push(browser_tiles(app, &shown))
        .push_maybe((!shown.is_empty()).then(|| {
            settings::section()
                .title(tr("Their downloads"))
                .add(switch(
                    "Take over large downloads",
                    settings.take,
                    "On (recommended): files over 100 MB come here in several parts and resume after a cut.",
                    "Off: the browser keeps them. They still show in this list.",
                    Message::Take,
                ))
                .add(switch(
                    "Private windows too",
                    settings.private,
                    "On: their downloads come here too. Their line leaves the list as soon as they end.",
                    "Off: the browser handles them alone and nothing of them comes here.",
                    Message::Private,
                ))
                .add_maybe((!closed.is_empty()).then(|| {
                    let says = fill(
                        tr("For private windows, allow the extension in the Extensions page of {}."),
                        &closed.join(", "),
                    );
                    settings::item_row(vec![
                        style::warned(style::symbol("web-browser-symbolic", 24).into()),
                        caption(says),
                    ])
                    .spacing(theme::spacing().space_s)
                }))
        }));
    frame(
        "web-browser-symbolic",
        tr("Browsers").to_owned(),
        tr("Connect a browser: what it downloads shows in this list too.").to_owned(),
        None,
        content.into(),
    )
}

/// The browsers as tiles, three a line, with the mark of Web apps' sites
/// (to connect, connecting, connected), and under them what to do next,
/// its room kept so that nothing moves
fn browser_tiles<'a>(app: &App, shown: &[&client::Seen]) -> Element<'a, Message> {
    if shown.is_empty() {
        return settings::section()
            .add(settings::item_row(vec![caption(tr(
                "None of the browsers that work with Downloads is installed.",
            ))]))
            .into();
    }
    // Firefox installs the extension by itself the first time it opens
    let first = |seen: &client::Seen| {
        seen.id == "org.mozilla.firefox" && seen.seen == 0 && !seen.lost && !seen.connected
    };
    let connecting = |seen: &client::Seen| !seen.connected && app.connecting.contains(&seen.id);
    let tiles = shown
        .iter()
        .map(|&seen| {
            let (mark, words) = if seen.connected {
                (style::Mark::Done, "Connected")
            } else if connecting(seen) {
                (style::Mark::Working, "Connecting…")
            } else if first(seen) {
                (style::Mark::Add, "Open it once")
            } else {
                (style::Mark::Add, "Not connected")
            };
            // (its own icon; the theme's browser where it has none)
            let mut named = widget::icon::from_name(seen.id.clone()).size(32);
            named.fallback = Some(widget::icon::IconFallback::Names(vec![
                "web-browser".into(),
            ]));
            let icon = widget::icon(named.handle()).size(32).into();
            let name = browser_list::browser_name(&seen.id).to_owned();
            let press = (!seen.connected).then(|| Message::Connect(seen.id.clone()));
            style::mark_tile(icon, name, tr(words).to_owned(), mark, press)
        })
        .collect();
    // The last one asked, still to add in the browser
    let asked = app
        .connecting
        .iter()
        .rev()
        .find(|id| shown.iter().any(|seen| seen.id == **id && connecting(seen)));
    let next = [
        asked.map_or_else(String::new, |id| {
            fill(
                tr("In the page that opened in {}, add the extension."),
                browser_list::browser_name(id),
            )
        }),
        tr("Firefox connects by itself the first time it opens.").to_owned(),
        tr("Choose a browser to add our extension to it.").to_owned(),
        String::new(),
    ];
    let shown_next = if asked.is_some() {
        0
    } else if shown.iter().any(|seen| first(seen)) {
        1
    } else if shown.iter().any(|seen| !seen.connected) {
        2
    } else {
        3
    };
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_xs)
        .push(style::tile_grid(tiles, 3))
        .push(style::one_of(
            next.into_iter().map(caption).collect(),
            shown_next,
        ))
        .into()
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
    if let Some(torrent) = item.torrent.as_ref().filter(|torrent| torrent.files > 0) {
        let files = if torrent.chosen > 0 && torrent.chosen < torrent.files {
            tr("{} of {}")
                .replacen("{}", &torrent.chosen.to_string(), 1)
                .replacen("{}", &torrent.files.to_string(), 1)
        } else {
            torrent.files.to_string()
        };
        facts = facts.add(fact("Files", files));
        if item.state == State::Running {
            facts = facts.add(fact("Sources", torrent.sources.to_string()));
        }
        if torrent.sent > 0 {
            facts = facts.add(fact("Sent to others", units::size(torrent.sent)));
        }
    }
    if let Some(video) = &item.video {
        if let Some(seconds) = video.duration {
            facts = facts.add(fact("Length", length(seconds)));
        }
        facts = facts.add(fact("Quality", quality_name(&video.quality).to_owned()));
    }
    if item.state == State::Done {
        facts = facts.add(fact("Arrived", arrived(app, item.ended)));
    }
    let source = client::source(item);
    if !source.is_empty() {
        facts = facts.add(fact("From", source));
    }
    if !item.browser.is_empty() {
        let name = browser_list::browser_name(&item.browser);
        let started = if item.private {
            fill(tr("{}, private window"), name)
        } else {
            name.to_owned()
        };
        facts = facts.add(fact("Started in", started));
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
    column = column
        .push(facts)
        .push_maybe(downloads_add_torrent::details(app, item.id));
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
