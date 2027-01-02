// The window's look: the menu with the downloads under way and the room on
// the disk at its foot (downloads_band.rs for the first), the pages (all downloads, a kind of file, search, settings), one shape of
// row for every line (its icon or thumbnail, its name and where it stands,
// what can be done), the grids of videos and pictures, and the details
// panel.

use crate::downloads_band::{self as band, Overall};
use crate::downloads_client::{self as client, Line, Page, Sort, When};
use crate::downloads_menu::{more, reaches};
use crate::downloads_panels as panels;
use crate::downloads_words::{moment, stands};
use crate::{Act, App, Message};
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::downloads_list::{self as list, Kind, Problem, State};
use sterenn_apps::i18n::{fill, tr, tr_n};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    "{} free on this computer",
    "Your downloads take {}.",
    "In progress",
    "Pause all",
    "Resume all",
    "Today",
    "Yesterday",
    "Last 7 days",
    "Earlier",
    "Arrived",
    "Downloading: {}",
    "Waiting: {}",
    "Paused: {}",
    "Nothing is downloading.",
    "Files: {}",
    "No files of this kind yet.",
    "Add links…",
    "Newest first",
    "Largest first",
    "By name",
    "Search",
    "Nothing found for “{}”.",
    "Their name or their site contains “{}”.",
    "Starting…",
    "No longer where it arrived",
    // A torrent of several files, arrived ("4 files · 738 MB · 13:25")
    "{} file",
    "{} files",
    // Where a torrent comes from, as a file shows its site
    "Torrent",
    "Pause",
    "Resume",
    "More actions",
    "Open",
    "Show in folder",
    "Download again",
    "New link…",
    "Free up space",
    "Open the link",
    "Try again",
    "Details",
    "Copy the address",
    "Download first",
    "Stop and delete…",
    "Remove from the list",
    "Size",
    "From",
    "Started in",
    "Folder",
    "Technical details",
    "Parts at once",
    "Resumes after a cut",
    "Yes",
    "No",
    "Speed",
    "{}/s",
    "Don’t slow down the internet",
    "Calls and games stay smooth while files arrive.",
    "Keep the computer awake",
    "While a file is downloading.",
    "How files are handled",
    "Browsers",
    "Connect a browser to see its downloads here.",
    "None of the browsers that work with Downloads is installed.",
    "Their downloads",
    "Connected",
    "Connecting…",
    "Open it once",
    "Not connected",
    "Firefox connects by itself the first time it opens.",
    "Choose a browser to add our extension to it.",
    "Connect…",
    // {} is a browser's name
    "In the page that opened in {}, add the extension.",
    // {} is one or more browsers' names, "Zen, Floorp"
    "For private windows, allow the extension in the Extensions page of {}.",
    "Private browsing too",
    "These downloads leave the list once finished.",
    "{}, private window",
    "Download large files here",
    "They resume after a cut.",
    "Minimum size",
    "The list",
    "Finished downloads",
    "Removed from the list after 3 months. The files stay.",
    "Clear the list…",
    "How downloads are handled.",
    "How files get here",
    "Ctrl",
    "A link from elsewhere",
    "Use Add links…, or paste or drop one here.",
    "From a browser",
    "Connect it in Browsers to see its downloads here.",
    "A cut no longer loses a download",
    "It resumes from where it stopped, even the next day.",
    "Large files come in several parts",
    "Over 100 MB, often faster. Two large files at a time.",
    "Found by kind, by day, by name",
    "The menu sorts them by kind. Search by name or site.",
    "Downloads are not available right now.",
    "The video of a web page",
    "In Add links…, paste the address of its page.",
    "Videos from web pages",
    "Video tool (yt-dlp)",
    // {} is a date: the day of the video tool's version
    "Version of {}",
    // {} is the tool's size ("46 MB")
    "Fetched when you save your first video ({}).",
    "Updating the video tool: {} of {}",
    "Checking…",
    "The last check failed. It tries again by itself.",
    "Check now",
    "Get it now",
    "Length",
    "Quality",
    // A torrent's details and settings
    "Files",
    "Sources",
    "Sent to others",
    "Videos and torrents",
    "Also send torrent pieces",
    "Only while a torrent downloads.",
];

/// The width of a page's content, as in Control Center
const WIDTH: f32 = 640.0;

/// A page this wide or wider has room for a line's speed at the end of
/// its bar
const ROOMY: f32 = 560.0;

/// The width of a page's content, beside the menu when it shows
fn content_width(app: &App) -> f32 {
    let menu = if app.core.nav_bar_active() && !app.core.is_condensed() {
        280.0
    } else {
        0.0
    };
    (app.width - menu - 2.0 * f32::from(theme::spacing().space_m)).min(WIDTH)
}

pub(crate) fn caption<'a>(words: impl Into<String>) -> Element<'a, Message> {
    style::dim_caption(words.into())
        .wrapping(Wrapping::Word)
        .width(Length::Fill)
        .into()
}

/// Said in the warning color: the line needs the person
pub(crate) fn warning_caption<'a>(words: impl Into<String>) -> Element<'a, Message> {
    style::caption(words.into())
        .wrapping(Wrapping::Word)
        .class(theme::Text::Custom(|theme| {
            cosmic::iced::widget::text::Style {
                color: Some(theme.cosmic().warning_color().into()),
                ..Default::default()
            }
        }))
        .width(Length::Fill)
        .into()
}

/// The room on the disk, and what the downloads take
fn space(app: &App) -> Option<(u64, u64, u64)> {
    let snapshot = app.snapshot.as_ref()?;
    let taken = snapshot
        .lines
        .iter()
        .filter(|line| !line.gone)
        .map(|line| match line.item.state {
            State::Done => line.item.size.unwrap_or(0),
            _ => line.item.got,
        })
        .sum();
    (snapshot.total > 0).then_some((snapshot.free, snapshot.total, taken))
}

/// The menu, with the downloads under way and the room on the disk at its
/// foot
pub fn nav_bar<'a>(
    app: &'a App,
    nav: &'a widget::nav_bar::Model,
) -> Option<Element<'a, cosmic::Action<Message>>> {
    use cosmic::app::Action;
    if !app.core.nav_bar_active() {
        return None;
    }
    let cosmic_theme::Spacing {
        space_xxs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    let menu = widget::segmented_button::vertical(nav)
        .on_activate(|id| cosmic::Action::Cosmic(Action::NavBar(id)))
        .apply(style::side_menu)
        .width(Length::Fill)
        .height(Length::Fill);
    let mut column = widget::column::with_capacity(3).push(menu);
    if let Some(band) = band::band(app) {
        column = column.push(band.map(cosmic::Action::App));
    }
    if let Some((free, total, taken)) = space(app) {
        let used = 1.0 - free as f32 / total as f32;
        let mut room = widget::column::with_capacity(3)
            .spacing(space_xxs)
            .push(text::body(fill(
                tr("{} free on this computer"),
                &units::size(free),
            )))
            .push(
                widget::progress_bar::determinate_linear(used.clamp(0.0, 1.0))
                    .width(Length::Fill)
                    .girth(4),
            );
        if taken > 0 {
            room = room.push(style::dim_caption(fill(
                tr("Your downloads take {}."),
                &units::size(taken),
            )));
        }
        let room: Element<'_, Message> = room
            .apply(widget::container)
            .padding([space_s, space_m, space_m, space_m])
            .into();
        column = column.push(room.map(cosmic::Action::App));
    }
    let width = if app.core.is_condensed() {
        Length::Fill
    } else {
        Length::Fixed(280.0)
    };
    Some(sterenn_apps::space_key::like_enter(
        column
            .apply(widget::container)
            .class(theme::Container::custom(widget::nav_bar::nav_bar_style))
            .width(width)
            .height(Length::Fill)
            .into(),
    ))
}

/// A page: its header, then its content, 640 px wide, scrolling when long
pub(crate) fn frame<'a>(
    symbol: &'static str,
    title: String,
    under: String,
    action: Option<Element<'a, Message>>,
    content: Element<'a, Message>,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_m,
        space_l,
        ..
    } = theme::spacing();
    let header = style::page_header_with(
        style::icon_disc(symbol, 44),
        title,
        vec![caption(under)],
        Some(style::with_help(
            action,
            tr("Help on this app"),
            Message::Help,
        )),
    );
    widget::column::with_capacity(5)
        .push(widget::space::vertical().height(space_xxs))
        .push(header)
        .push(widget::space::vertical().height(space_m))
        .push(content)
        .push(widget::space::vertical().height(space_l))
        .max_width(WIDTH)
        .width(Length::Fill)
        .apply(widget::container)
        .center_x(Length::Fill)
        .padding([0, theme::spacing().space_m])
        .apply(widget::scrollable)
        .id(widget::Id::new(sterenn_apps::page_keys::PAGE))
        .into()
}

/// The page shown
pub fn page(app: &App) -> Element<'_, Message> {
    if app.snapshot.is_none() {
        let (says, content) = match &app.lost_card {
            Some(card) => (
                tr("Downloads are not available right now."),
                card.view(Message::LostCard),
            ),
            None => (tr("Starting…"), widget::space::vertical().height(0).into()),
        };
        return frame(
            "folder-download-symbolic",
            tr("All downloads").to_owned(),
            says.to_owned(),
            None,
            content,
        );
    }
    // A child whose allowed apps leave Downloads out (a rule changed while
    // the window was open): the engine takes nothing, the page says why
    if !app.allowed() {
        let row = settings::item_row(vec![
            style::symbol("changes-prevent-symbolic", 24).into(),
            widget::column::with_capacity(2)
                .spacing(2)
                .push(style::row_title(tr("Not allowed for this account")))
                .push(caption(tr("A parent can allow it in Parental controls.")))
                .into(),
        ]);
        return frame(
            "folder-download-symbolic",
            tr("All downloads").to_owned(),
            String::new(),
            None,
            settings::section()
                .add(row.spacing(theme::spacing().space_s))
                .into(),
        );
    }
    if !app.query.trim().is_empty() {
        return search(app);
    }
    match app.page {
        Page::Browsers => panels::browsers_page(app),
        Page::Notifications => crate::downloads_notices::page(app),
        Page::Settings => panels::settings_page(app),
        Page::All => list_page(app, Page::All),
        Page::Kind(kind) => list_page(app, Page::Kind(kind)),
    }
}

fn page_title(page: Page) -> (&'static str, &'static str) {
    match page {
        Page::All | Page::Browsers | Page::Notifications | Page::Settings => {
            ("All downloads", "folder-download-symbolic")
        }
        Page::Kind(Kind::Video) => ("Videos", "video-x-generic-symbolic"),
        Page::Kind(Kind::Music) => ("Music", "audio-x-generic-symbolic"),
        Page::Kind(Kind::Picture) => ("Pictures", "image-x-generic-symbolic"),
        Page::Kind(Kind::Document) => ("Documents", "x-office-document-symbolic"),
        Page::Kind(Kind::Other) => ("Other files", "package-x-generic-symbolic"),
    }
}

fn sort_index(sort: Sort) -> usize {
    match sort {
        Sort::Newest => 0,
        Sort::Largest => 1,
        Sort::Name => 2,
    }
}

const SORTS: [&str; 3] = ["Newest first", "Largest first", "By name"];

/// All downloads, or the files of a kind: what is under way, then what
/// arrived, by day (or in the order asked)
fn list_page(app: &App, page: Page) -> Element<'_, Message> {
    let space_m = theme::spacing().space_m;
    let lines = app.lines();
    let under_way = client::under_way(lines, page, "");
    let arrived = client::arrived(lines, page, "", app.sort);
    let (title, symbol) = page_title(page);
    // Under the title, what the page holds: what is under way is in the
    // band at the foot of the menu, here only when the menu is hidden
    let busy = if app.core.nav_bar_active() {
        String::new()
    } else {
        band::summary(&under_way)
    };
    let counts = Overall::of(under_way.iter().copied()).counts();
    let under = if !busy.is_empty() {
        busy
    } else if arrived.is_empty() && !counts.is_empty() {
        counts
    } else if arrived.is_empty() && page == Page::All {
        tr("Nothing is downloading.").to_owned()
    } else {
        let size: u64 = arrived.iter().map(|line| line.item.size.unwrap_or(0)).sum();
        format!(
            "{} · {}",
            fill(tr("Files: {}"), &arrived.len().to_string()),
            units::size(size)
        )
    };
    let action: Element<'_, Message> = widget::button::standard(tr("Add links…"))
        .on_press(Message::AddLinks(String::new()))
        .into();
    if under_way.is_empty() && arrived.is_empty() {
        let content = match page {
            Page::All => panels::first_time(app),
            Page::Kind(Kind::Video) => panels::no_videos(app),
            _ => caption(tr("No files of this kind yet.")),
        };
        return frame(symbol, tr(title).to_owned(), under, Some(action), content);
    }
    let mut content = widget::column::with_capacity(6).spacing(space_m);
    if !under_way.is_empty() {
        // A closed browser's downloads wait for it, whatever is asked here.
        // A failed or expired line is neither paused nor resumed
        let reachable: Vec<&&Line> = under_way
            .iter()
            .filter(|line| reaches(app, &line.item))
            .filter(|line| {
                matches!(
                    line.item.state,
                    State::Running | State::Waiting | State::Offline | State::Paused | State::Full
                )
            })
            .collect();
        let all_paused = reachable.iter().all(|line| {
            line.item.state != State::Running
                && line.item.state != State::Waiting
                && line.item.state != State::Offline
        });
        let (label, pause) = if all_paused {
            (tr("Resume all"), false)
        } else {
            (tr("Pause all"), true)
        };
        let mut section = settings::section();
        for line in &under_way {
            section = section.add(row(app, line));
        }
        let all = (!reachable.is_empty()).then_some((label, Message::PauseAll(pause)));
        content = content.push(titled(head(tr("In progress"), all), section));
    }
    let grid = matches!(page, Page::Kind(Kind::Video | Kind::Picture));
    for (at, (when, group)) in groups(app, &arrived, grid).into_iter().enumerate() {
        let title = match when {
            Some(When::Today) => tr("Today"),
            Some(When::Yesterday) => tr("Yesterday"),
            Some(When::ThisWeek) => tr("Last 7 days"),
            Some(When::Earlier) => tr("Earlier"),
            None => tr("Arrived"),
        };
        let list: Element<'_, Message> = if grid {
            tiles(app, &group)
        } else {
            let mut section = settings::section();
            for line in group {
                section = section.add(row(app, line));
            }
            section.into()
        };
        // (the order of the files, beside the first of their titles)
        let head = if at == 0 {
            let sorts: Vec<&'static str> = SORTS.iter().map(|sort| tr(sort)).collect();
            widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(text::heading(title).width(Length::Fill))
                .push(style::choices(&sorts, sort_index(app.sort), Message::Sort))
                .height(32)
                .into()
        } else {
            head(title, None)
        };
        content = content.push(titled(head, list));
    }
    frame(
        symbol,
        tr(title).to_owned(),
        under,
        Some(action),
        content.into(),
    )
}

/// The files arrived, by day when the newest come first, else in one group
fn groups<'a>(app: &App, arrived: &[&'a Line], album: bool) -> Vec<(Option<When>, Vec<&'a Line>)> {
    if app.sort != Sort::Newest {
        return vec![(None, arrived.to_vec())];
    }
    let now = list::now();
    let mut groups: Vec<(Option<When>, Vec<&Line>)> = Vec::new();
    for line in arrived {
        let when = match client::when(line.item.ended, now, app.offset) {
            // An album fills its rows: the last 7 days, then the rest
            When::Today | When::Yesterday if album => When::ThisWeek,
            when => when,
        };
        match groups.last_mut() {
            Some((Some(last), group)) if *last == when => group.push(line),
            _ => groups.push((Some(when), vec![line])),
        }
    }
    groups
}

/// The search: what is under way and what arrived, whose name or site has
/// the words
fn search(app: &App) -> Element<'_, Message> {
    let words = app.query.trim();
    let lines = app.lines();
    let mut found: Vec<&Line> = client::under_way(lines, Page::All, words);
    found.extend(client::arrived(lines, Page::All, words, Sort::Newest));
    let under = if found.is_empty() {
        fill(tr("Nothing found for “{}”."), words)
    } else {
        fill(tr("Their name or their site contains “{}”."), words)
    };
    let mut section = settings::section();
    for line in &found {
        section = section.add(row(app, line));
    }
    let content: Element<'_, Message> = if found.is_empty() {
        widget::space::vertical().height(0).into()
    } else {
        section.into()
    };
    frame(
        "system-search-symbolic",
        tr("Search").to_owned(),
        under,
        None,
        content,
    )
}

/// A section's title, with what can be done to the whole section
fn head<'a>(title: &'static str, action: Option<(&'static str, Message)>) -> Element<'a, Message> {
    let mut row = widget::row::with_capacity(2)
        .align_y(Alignment::Center)
        .push(text::heading(title).width(Length::Fill));
    if let Some((label, message)) = action {
        row = row.push(style::quiet_button(label).on_press(message));
    }
    row.height(32).into()
}

fn titled<'a>(
    head: Element<'a, Message>,
    list: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(head)
        .push(list)
        .into()
}

/// What stands for a file: its thumbnail when the system has one, else
/// its kind's icon, in a square of 40
pub(crate) fn face<'a>(line: &Line) -> Element<'a, Message> {
    let inside: Element<'a, Message> = match &line.thumbnail {
        Some(path) => widget::image(widget::image::Handle::from_path(path))
            .content_fit(cosmic::iced::ContentFit::Cover)
            .width(40)
            .height(40)
            .into(),
        None => widget::icon::from_name(client::icon_name(&line.item))
            .size(32)
            .into(),
    };
    widget::container(inside).center_x(40).center_y(40).into()
}

fn symbol_button<'a>(
    icon: &'static str,
    name: &'static str,
    message: Message,
) -> Element<'a, Message> {
    let button = widget::button::icon(widget::icon::from_name(icon))
        .name(name)
        .on_press(message);
    sterenn_apps::tip::above(button, name)
}

fn buttons<'a>(first: Element<'a, Message>, second: Element<'a, Message>) -> Element<'a, Message> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(first)
        .push(second)
        .into()
}

/// One line of the list: under way (its bar between its name and where it
/// stands) or arrived (its size, when, its site)
fn row<'a>(app: &App, line: &Line) -> Element<'a, Message> {
    let id = line.item.id;
    let item = &line.item;
    let space_s = theme::spacing().space_s;
    let title: Element<'a, Message> = if line.gone {
        style::dim_title(item_name(line)).ellipsize(ONE_LINE).into()
    } else {
        style::row_title(item_name(line)).ellipsize(ONE_LINE).into()
    };
    if item.state == State::Done {
        let about = if line.gone {
            format!(
                "{} · {}",
                units::size(item.size.unwrap_or(0)),
                tr("No longer where it arrived")
            )
        } else {
            // A torrent of several files: how many came ("4 files · 738 MB")
            let mut about: Vec<String> = item
                .torrent
                .as_ref()
                .filter(|torrent| torrent.folder)
                .map(|torrent| {
                    fill(
                        tr_n("{} file", "{} files", u64::from(torrent.chosen)),
                        &torrent.chosen.to_string(),
                    )
                })
                .into_iter()
                .collect();
            about.extend([
                units::size(item.size.unwrap_or(0)),
                moment(app, item.ended, true),
                client::source(item),
            ]);
            // A file from no site (made by the page itself) has no source
            about.retain(|part| !part.is_empty());
            about.join(" · ")
        };
        let lines = widget::column::with_capacity(2)
            .spacing(2)
            .push(title)
            .push(caption(about))
            .width(Length::Fill);
        let action: Element<'a, Message> = if line.gone {
            widget::button::standard(tr("Download again"))
                .on_press(Message::Row(id, Act::Again))
                .into()
        } else if list::is_program(&item.name) {
            widget::button::standard(tr("Show in folder"))
                .on_press(Message::Row(id, Act::ShowInFolder))
                .into()
        } else {
            widget::button::standard(tr("Open"))
                .on_press(Message::Row(id, Act::Open))
                .into()
        };
        return settings::item_row(vec![
            face(line),
            lines.into(),
            buttons(action, more(app, line)),
        ])
        .spacing(space_s)
        .into();
    }
    let (mut words, warns) = stands(app, line);
    let speed = (item.state == State::Running && item.speed > 0)
        .then(|| fill(tr("{}/s"), &units::size(item.speed)));
    // A narrow window: the speed ends the words, which wrap
    let roomy = content_width(app) >= ROOMY;
    if let Some(speed) = speed.as_ref().filter(|_| !roomy) {
        words = format!("{words} · {speed}");
    }
    let share = match item.size {
        Some(size) if size > 0 => (item.got as f32 / size as f32).clamp(0.0, 1.0),
        _ => 0.0,
    };
    let said = if warns {
        warning_caption(words)
    } else {
        caption(words)
    };
    // (a download that failed has no bar: nothing is on its way)
    let bar = (item.state != State::Failed).then(|| {
        widget::progress_bar::determinate_linear(share)
            .width(Length::Fill)
            .girth(6)
    });
    let lines = widget::column::with_capacity(3)
        .spacing(6)
        .push(title)
        .push_maybe(bar)
        .push(
            // The speed at the end of the bar, at the same place on every
            // line, to compare them at a glance
            widget::row::with_capacity(2)
                .spacing(space_s)
                .push(said)
                .push_maybe(speed.filter(|_| roomy).map(style::dim_caption)),
        )
        .width(Length::Fill);
    let action: Element<'a, Message> = match (item.state, item.problem) {
        (State::Expired, _) => widget::button::standard(tr("New link…"))
            .on_press(Message::Row(id, Act::NewLink))
            .into(),
        (State::Full, _) => widget::button::standard(tr("Free up space"))
            .on_press(Message::Row(id, Act::FreeSpace))
            .into(),
        (State::Failed, problem) if opens_the_link(problem) => {
            widget::button::standard(tr("Open the link"))
                .on_press(Message::Row(id, Act::OpenLink))
                .into()
        }
        (State::Failed, problem) if menu_only(problem) => symbol_button(
            "view-more-symbolic",
            tr("More actions"),
            Message::Details(Some(id)),
        ),
        (State::Failed, _) => widget::button::standard(tr("Try again"))
            .on_press(Message::Row(id, Act::Again))
            .into(),
        (State::Paused, _) => symbol_button(
            "media-playback-start-symbolic",
            tr("Resume"),
            Message::Row(id, Act::Resume),
        ),
        _ => symbol_button(
            "media-playback-pause-symbolic",
            tr("Pause"),
            Message::Row(id, Act::Pause),
        ),
    };
    // A browser's own download while the browser is closed: nothing to
    // pause or resume from here
    let action = if (item.state == State::Failed && menu_only(item.problem))
        || (item.state != State::Failed && !reaches(app, item))
    {
        more(app, line)
    } else {
        buttons(action, more(app, line))
    };
    settings::item_row(vec![face(line), lines.into(), action])
        .spacing(space_s)
        .into()
}

/// A failed line whose site has it all the same: watched there, or
/// fetched from the browser
fn opens_the_link(problem: Problem) -> bool {
    matches!(
        problem,
        Problem::Denied
            | Problem::Page
            | Problem::Missing
            | Problem::Protected
            | Problem::SignIn
            | Problem::Country
            | Problem::NoVideo
    )
}

/// A failed line nothing can be done about from here, but remove it
fn menu_only(problem: Problem) -> bool {
    matches!(
        problem,
        Problem::Insecure | Problem::Link | Problem::Adult | Problem::Off
    )
}

/// Long names are cut in the middle, so that the extension stays
const ONE_LINE: Ellipsize = Ellipsize::Middle(EllipsizeHeightLimit::Lines(1));

/// A line's name (a link without one shows its site)
pub(crate) fn item_name(line: &Line) -> String {
    if line.item.name.is_empty() {
        client::source(&line.item)
    } else {
        line.item.name.clone()
    }
}

/// The videos and pictures that arrived, as an album: three in a row
fn tiles<'a>(app: &App, lines: &[&Line]) -> Element<'a, Message> {
    let space_xs = theme::spacing().space_xs;
    let mut grid = widget::column::with_capacity(lines.len().div_ceil(3)).spacing(space_xs);
    for chunk in lines.chunks(3) {
        let mut row = widget::row::with_capacity(3).spacing(space_xs);
        for line in chunk {
            row = row.push(tile(app, line));
        }
        grid = grid.push(row);
    }
    grid.into()
}

fn tile<'a>(app: &App, line: &Line) -> Element<'a, Message> {
    let item = &line.item;
    // The page already says the kind: the name goes without its extension
    let name = item_name(line);
    let name = match name.rsplit_once('.') {
        Some((stem, end)) if !stem.is_empty() && end.len() <= 5 && !end.contains(' ') => {
            stem.to_owned()
        }
        _ => name,
    };
    let title: Element<'a, Message> = if line.gone {
        style::dim_title(name).ellipsize(ONE_LINE).into()
    } else {
        style::row_title(name).ellipsize(ONE_LINE).into()
    };
    let about = if line.gone {
        tr("No longer where it arrived").to_owned()
    } else {
        format!(
            "{} · {}",
            units::size(item.size.unwrap_or(0)),
            moment(app, item.ended, false)
        )
    };
    let picture: Element<'a, Message> = match &line.thumbnail {
        Some(path) => {
            let image = widget::image(widget::image::Handle::from_path(path))
                .content_fit(cosmic::iced::ContentFit::Cover)
                .width(189)
                .height(106);
            if item.kind() == Kind::Video {
                cosmic::iced::widget::stack![image, play_disc()].into()
            } else {
                image.into()
            }
        }
        None => widget::icon::from_name(client::icon_name(item))
            .size(64)
            .apply(widget::container)
            .center_x(189)
            .center_y(106)
            .into(),
    };
    // The menu sits beside the name, so the caption has the whole width
    // ("312 Mo · Aujourd’hui à 15:07" on one line)
    let card = widget::column::with_capacity(4)
        .push(picture)
        .push(widget::space::vertical().height(4))
        .push(
            widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(widget::container(title).width(Length::Fill).clip(true))
                .push(more(app, line)),
        )
        .push(
            style::dim_caption(about)
                .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)))
                .width(189),
        );
    let open = if line.gone { Act::Again } else { Act::Open };
    widget::button::custom(card)
        .class(style::tile_style(false))
        .padding(8)
        .width(205)
        .name(item_name(line))
        .on_press(Message::Row(item.id, open))
        .into()
}

/// The round play sign over a video's picture: the accent disc of the
/// page headers
fn play_disc<'a>() -> Element<'a, Message> {
    style::icon_disc("media-playback-start-symbolic", 40)
        .apply(widget::container)
        .center_x(189)
        .center_y(106)
        .into()
}
