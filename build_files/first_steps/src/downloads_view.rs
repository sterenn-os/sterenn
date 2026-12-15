// The window's look: the menu with the room on the disk at its foot, the
// pages (all downloads, a kind of file, search, settings), one shape of
// row for every line (its icon or thumbnail, its name and where it stands,
// what can be done), the grids of videos and pictures, and the details
// panel.

use crate::downloads_client::{self as client, Line, Page, Sort, When};
use crate::{Act, App, Message};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::downloads_list::{self as list, Kind, Problem, State};
use sterenn_apps::i18n::{fill, language, tr};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    "{}%",
    "about {} min left",
    "about {} h left",
    "{} of {}",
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
    "Everything arrived.",
    "Files: {}",
    "No files of this kind yet.",
    "Add links…",
    "Newest first",
    "Largest first",
    "By name",
    "Search",
    "Nothing found for “{}”.",
    "Their name or their site contains “{}”.",
    "Waiting for its turn.",
    "Waiting for its turn: two large files download at a time.",
    "Waiting for the connection. It resumes by itself.",
    "Paused",
    "Starting…",
    "This link has expired. Paste a new link from its site: it resumes from here.",
    "Not enough room on this computer: {} missing.",
    "The site no longer has this file.",
    "The site asks you to sign in: download it from your browser.",
    "This link opens a web page, not a file.",
    "The connection to this site could not be checked: nothing was downloaded.",
    "The site kept failing. Try again later.",
    "The file could not be written in your Downloads folder.",
    "This is not a web link.",
    "The download stopped. Try again.",
    "No longer where it arrived",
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
    "Arrived on",
    "From",
    "Folder",
    "Technical details",
    "Parts at once",
    "Resumes after a cut",
    "Yes",
    "No",
    "Speed",
    "{}/s",
    "Leave room for the others",
    "On: downloads use about half of the connection, so calls and games stay smooth.",
    "Off: downloads use all of it.",
    "Keep the computer awake",
    "On (recommended): it does not go to sleep while a file is downloading.",
    "Off: it may go to sleep. Downloads resume when it wakes.",
    "How files are handled",
    "The list",
    "Finished downloads",
    "A line leaves the list by itself after 3 months. The files stay where they are.",
    "Clear the list…",
    "How downloads are handled. Nothing technical to set.",
    "How files get here",
    "A link from elsewhere",
    "Add links…, paste one with Ctrl + V, or drop one on this window.",
    "A cut no longer loses a download",
    "It waits for the connection and resumes from where it stopped, even the next day.",
    "Large files come in several parts",
    "Over 100 MB, up to four parts at once: often faster, and two large files at a time.",
    "Found by kind, by day, by name",
    "The menu sorts the files by kind; the search finds a word of their name or their site.",
    "Downloads are not available right now.",
];

/// The width of a page's content, as in Control Center
const WIDTH: f32 = 640.0;

/// "45%", rounded down: never 100% before the end
fn percent(share: f64) -> String {
    let percent = (share.clamp(0.0, 1.0) * 100.0).floor() as u32;
    fill(tr("{}%"), &percent.to_string())
}

/// "about 3 min left", "about 2 h left"
fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60).max(1);
    if minutes < 60 {
        fill(tr("about {} min left"), &minutes.to_string())
    } else {
        fill(tr("about {} h left"), &minutes.div_ceil(60).to_string())
    }
}

/// "2.0 GB of 4.7 GB"
fn of(got: u64, size: u64) -> String {
    tr("{} of {}")
        .replacen("{}", &units::size(got), 1)
        .replacen("{}", &units::size(size), 1)
}

fn caption<'a>(words: impl Into<String>) -> Element<'a, Message> {
    style::dim_caption(words.into())
        .wrapping(Wrapping::Word)
        .width(Length::Fill)
        .into()
}

/// Said in the warning color: the line needs the person
fn warning_caption<'a>(words: impl Into<String>) -> Element<'a, Message> {
    text::caption(words.into())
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

/// The menu, with the room on the disk at its foot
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
    let menu = widget::nav_bar(nav, |id| cosmic::Action::Cosmic(Action::NavBar(id)))
        .into_container()
        .width(Length::Fill)
        .height(Length::Fill);
    let mut column = widget::column::with_capacity(2).push(menu);
    if let Some((free, total, taken)) = crate::space(app) {
        let used = 1.0 - free as f32 / total as f32;
        let room: Element<'_, Message> = widget::column::with_capacity(3)
            .spacing(space_xxs)
            .push(text::body(fill(
                tr("{} free on this computer"),
                &units::size(free),
            )))
            .push(
                widget::progress_bar::determinate_linear(used.clamp(0.0, 1.0))
                    .width(Length::Fill)
                    .girth(4),
            )
            .push(style::dim_caption(fill(
                tr("Your downloads take {}."),
                &units::size(taken),
            )))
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
fn frame<'a>(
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
        action,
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
        let says = if app.lost {
            tr("Downloads are not available right now.")
        } else {
            tr("Starting…")
        };
        return frame(
            "folder-download-symbolic",
            tr("All downloads").to_owned(),
            says.to_owned(),
            None,
            widget::space::vertical().height(0).into(),
        );
    }
    if !app.query.trim().is_empty() {
        return search(app);
    }
    match app.page {
        Page::Settings => settings_page(app),
        Page::All => list_page(app, Page::All),
        Page::Kind(kind) => list_page(app, Page::Kind(kind)),
    }
}

fn page_title(page: Page) -> (&'static str, &'static str) {
    match page {
        Page::All | Page::Settings => ("All downloads", "folder-download-symbolic"),
        Page::Kind(Kind::Video) => ("Videos", "video-x-generic-symbolic"),
        Page::Kind(Kind::Music) => ("Music", "audio-x-generic-symbolic"),
        Page::Kind(Kind::Picture) => ("Pictures", "image-x-generic-symbolic"),
        Page::Kind(Kind::Document) => ("Documents", "x-office-document-symbolic"),
        Page::Kind(Kind::Other) => ("Other files", "package-x-generic-symbolic"),
    }
}

/// The sentence under the title: what runs, what waits, the time left
fn summary(lines: &[&Line]) -> String {
    let count = |state: State| lines.iter().filter(|line| line.item.state == state).count();
    let running = count(State::Running);
    let waiting = count(State::Waiting) + count(State::Offline);
    let paused = count(State::Paused);
    let mut parts = Vec::new();
    if running > 0 {
        parts.push(fill(tr("Downloading: {}"), &running.to_string()));
    }
    if waiting > 0 {
        parts.push(fill(tr("Waiting: {}"), &waiting.to_string()));
    }
    if paused > 0 {
        parts.push(fill(tr("Paused: {}"), &paused.to_string()));
    }
    let left = lines.iter().filter_map(|line| line.item.left).max();
    if let Some(left) = left.filter(|_| running > 0) {
        parts.push(time_left(left));
    }
    parts.join(" · ")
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
    let busy = summary(&under_way);
    let under = if !busy.is_empty() {
        busy
    } else if page == Page::All {
        if arrived.is_empty() {
            tr("Nothing is downloading.").to_owned()
        } else {
            tr("Everything arrived.").to_owned()
        }
    } else {
        let size: u64 = arrived.iter().map(|line| line.item.size.unwrap_or(0)).sum();
        format!(
            "{} · {}",
            fill(tr("Files: {}"), &arrived.len().to_string()),
            units::size(size)
        )
    };
    let action: Element<'_, Message> = if page == Page::All {
        widget::button::standard(tr("Add links…"))
            .on_press(Message::AddLinks(String::new()))
            .into()
    } else {
        let sorts: Vec<&'static str> = SORTS.iter().map(|sort| tr(sort)).collect();
        widget::dropdown(sorts, Some(sort_index(app.sort)), Message::Sort).into()
    };
    if under_way.is_empty() && arrived.is_empty() {
        let content = if page == Page::All {
            first_time()
        } else {
            caption(tr("No files of this kind yet."))
        };
        return frame(symbol, tr(title).to_owned(), under, Some(action), content);
    }
    let mut content = widget::column::with_capacity(6).spacing(space_m);
    if !under_way.is_empty() {
        let all_paused = under_way.iter().all(|line| {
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
        content = content.push(titled(
            head(tr("In progress"), Some((label, Message::PauseAll(pause)))),
            section,
        ));
    }
    let grid = matches!(page, Page::Kind(Kind::Video | Kind::Picture));
    for (when, group) in groups(app, &arrived) {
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
        content = content.push(titled(head(title, None), list));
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
fn groups<'a>(app: &App, arrived: &[&'a Line]) -> Vec<(Option<When>, Vec<&'a Line>)> {
    if app.sort != Sort::Newest {
        return vec![(None, arrived.to_vec())];
    }
    let now = list::now();
    let mut groups: Vec<(Option<When>, Vec<&Line>)> = Vec::new();
    for line in arrived {
        let when = client::when(line.item.ended, now, app.offset);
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
        row = row.push(widget::button::link(label).on_press(message));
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
fn face<'a>(line: &Line) -> Element<'a, Message> {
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
    widget::button::icon(widget::icon::from_name(icon))
        .name(name)
        .tooltip(name)
        .on_press(message)
        .into()
}

/// A line's menu: the symbol, and the menu open under it
fn more<'a>(app: &App, line: &Line) -> Element<'a, Message> {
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
    let entries = menu_entries(line);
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
                .width(250)
                .class(theme::Container::Dropdown),
        )
        .on_close(Message::Menu(None))
        .position(widget::popover::Position::Bottom)
        .into()
}

/// The entries of a line's menu (None: a separator)
fn menu_entries(line: &Line) -> Vec<Option<(&'static str, Message)>> {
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
            if matches!(state, State::Waiting | State::Paused | State::Offline) {
                entries.push(act("Download first", Act::First));
            }
            entries.push(details);
            entries.push(act("Copy the address", Act::CopyLink));
            entries.push(None);
            entries.push(act("Stop and delete…", Act::Stop));
            entries
        }
    }
}

fn buttons<'a>(first: Element<'a, Message>, second: Element<'a, Message>) -> Element<'a, Message> {
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(first)
        .push(second)
        .into()
}

/// Where a line under way stands, in words, and whether it needs the person
fn stands(app: &App, line: &Line) -> (String, bool) {
    let item = &line.item;
    let figures = |end: &str| {
        let mut parts = Vec::new();
        match item.size {
            Some(size) if size > 0 => {
                parts.push(percent(item.got as f64 / size as f64));
                parts.push(of(item.got, size));
            }
            _ if item.got > 0 => parts.push(units::size(item.got)),
            Some(size) => parts.push(units::size(size)),
            None => {}
        }
        if !end.is_empty() {
            parts.push(end.to_owned());
        }
        parts.join(" · ")
    };
    match item.state {
        State::Running => {
            let left = item.left.map(time_left).unwrap_or_default();
            let starting = item.got == 0 && item.speed == 0;
            (
                figures(if starting { tr("Starting…") } else { &left }),
                false,
            )
        }
        State::Waiting => {
            let large_running = app
                .lines()
                .iter()
                .filter(|other| other.item.state == State::Running && other.item.is_large())
                .count();
            let words = if item.is_large() && large_running >= 2 {
                tr("Waiting for its turn: two large files download at a time.")
            } else {
                tr("Waiting for its turn.")
            };
            (figures(words), false)
        }
        State::Offline => (
            figures(tr("Waiting for the connection. It resumes by itself.")),
            false,
        ),
        State::Paused => (figures(tr("Paused")), false),
        State::Expired => (
            tr("This link has expired. Paste a new link from its site: it resumes from here.")
                .to_owned(),
            true,
        ),
        State::Full => {
            let left = item.size.unwrap_or(0).saturating_sub(item.got);
            let missing = app.snapshot.as_ref().map_or(left, |snapshot| {
                (left + 200_000_000).saturating_sub(snapshot.free)
            });
            (
                fill(
                    tr("Not enough room on this computer: {} missing."),
                    &units::size(missing.max(1)),
                ),
                true,
            )
        }
        State::Failed => (problem_words(item.problem).to_owned(), true),
        State::Done => (String::new(), false),
    }
}

pub fn problem_words(problem: Problem) -> &'static str {
    match problem {
        Problem::Missing => tr("The site no longer has this file."),
        Problem::Denied => tr("The site asks you to sign in: download it from your browser."),
        Problem::Page => tr("This link opens a web page, not a file."),
        Problem::Insecure => {
            tr("The connection to this site could not be checked: nothing was downloaded.")
        }
        Problem::Server => tr("The site kept failing. Try again later."),
        Problem::Disk => tr("The file could not be written in your Downloads folder."),
        Problem::Link => tr("This is not a web link."),
        Problem::None | Problem::Other => tr("The download stopped. Try again."),
    }
}

/// "14:32" today and yesterday, else the date ("12/4/2026", "04/12/2026")
fn moment(app: &App, ended: u64) -> String {
    let local = ended as i64 + app.offset;
    let day = local.div_euclid(86_400);
    let minutes = local.rem_euclid(86_400) / 60;
    match client::when(ended, list::now(), app.offset) {
        When::Today | When::Yesterday => format!("{:02}:{:02}", minutes / 60, minutes % 60),
        _ => date(day),
    }
}

/// A day (days since 1970) as the session language writes dates
pub fn date(day: i64) -> String {
    // (Howard Hinnant's civil_from_days)
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let d = of_year - (153 * shifted + 2) / 5 + 1;
    let m = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let y = year_of_era + era * 400 + i64::from(m <= 2);
    match language() {
        None => format!("{m}/{d}/{y}"),
        Some("de" | "pl") => format!("{d}.{m}.{y}"),
        Some("nl") => format!("{d}-{m}-{y}"),
        Some(_) => format!("{d:02}/{m:02}/{y}"),
    }
}

/// One line of the list: under way (its bar between its name and where it
/// stands) or arrived (its size, when, its site)
fn row<'a>(app: &App, line: &Line) -> Element<'a, Message> {
    let id = line.item.id;
    let item = &line.item;
    let space_s = theme::spacing().space_s;
    let title: Element<'a, Message> = if line.gone {
        style::dim_title(item_name(line)).into()
    } else {
        style::row_title(item_name(line)).into()
    };
    if item.state == State::Done {
        let about = if line.gone {
            format!(
                "{} · {}",
                units::size(item.size.unwrap_or(0)),
                tr("No longer where it arrived")
            )
        } else {
            format!(
                "{} · {} · {}",
                units::size(item.size.unwrap_or(0)),
                moment(app, item.ended),
                item.site()
            )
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
    let (words, warns) = stands(app, line);
    let share = match item.size {
        Some(size) if size > 0 => (item.got as f32 / size as f32).clamp(0.0, 1.0),
        _ => 0.0,
    };
    let said = if warns {
        warning_caption(words)
    } else {
        caption(words)
    };
    let lines = widget::column::with_capacity(3)
        .spacing(6)
        .push(title)
        .push(
            widget::progress_bar::determinate_linear(share)
                .width(Length::Fill)
                .girth(6),
        )
        .push(said)
        .width(Length::Fill);
    let action: Element<'a, Message> = match (item.state, item.problem) {
        (State::Expired, _) => widget::button::standard(tr("New link…"))
            .on_press(Message::Row(id, Act::NewLink))
            .into(),
        (State::Full, _) => widget::button::standard(tr("Free up space"))
            .on_press(Message::Row(id, Act::FreeSpace))
            .into(),
        (State::Failed, Problem::Denied | Problem::Page | Problem::Missing) => {
            widget::button::standard(tr("Open the link"))
                .on_press(Message::Row(id, Act::OpenLink))
                .into()
        }
        (State::Failed, Problem::Insecure | Problem::Link) => symbol_button(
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
    let action = if matches!(
        (item.state, item.problem),
        (State::Failed, Problem::Insecure | Problem::Link)
    ) {
        more(app, line)
    } else {
        buttons(action, more(app, line))
    };
    settings::item_row(vec![face(line), lines.into(), action])
        .spacing(space_s)
        .into()
}

/// A long name cut in the middle, so that its end (the extension) stays
fn item_name(line: &Line) -> String {
    let name = &line.item.name;
    if name.is_empty() {
        return line.item.site().to_owned();
    }
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= 60 {
        return name.clone();
    }
    let start: String = chars[..36].iter().collect();
    let end: String = chars[chars.len() - 20..].iter().collect();
    format!("{start}…{end}")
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
    let title: Element<'a, Message> = if line.gone {
        style::dim_title(item_name(line))
            .wrapping(Wrapping::None)
            .into()
    } else {
        style::row_title(item_name(line))
            .wrapping(Wrapping::None)
            .into()
    };
    let about = if line.gone {
        tr("No longer where it arrived").to_owned()
    } else {
        format!(
            "{} · {}",
            units::size(item.size.unwrap_or(0)),
            moment(app, item.ended)
        )
    };
    let picture: Element<'a, Message> = match &line.thumbnail {
        Some(path) => widget::image(widget::image::Handle::from_path(path))
            .content_fit(cosmic::iced::ContentFit::Cover)
            .width(189)
            .height(106)
            .into(),
        None => widget::icon::from_name(client::icon_name(item))
            .size(64)
            .apply(widget::container)
            .center_x(189)
            .center_y(106)
            .into(),
    };
    let card = widget::column::with_capacity(4)
        .spacing(2)
        .push(picture)
        .push(widget::space::vertical().height(4))
        .push(widget::container(title).width(189).clip(true))
        .push(
            widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(style::dim_caption(about).width(Length::Fill))
                .push(more(app, line)),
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

/// The list before the first download: how files get here
fn first_time<'a>() -> Element<'a, Message> {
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
            "Add links…, paste one with Ctrl + V, or drop one on this window.",
        ))
        .add(explains(
            "network-wireless-symbolic",
            "A cut no longer loses a download",
            "It waits for the connection and resumes from where it stopped, even the next day.",
        ))
        .add(explains(
            "view-grid-symbolic",
            "Large files come in several parts",
            "Over 100 MB, up to four parts at once: often faster, and two large files at a time.",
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

fn settings_page(app: &App) -> Element<'_, Message> {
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
    let content = widget::column::with_capacity(2)
        .spacing(theme::spacing().space_m)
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
        let day = (item.ended as i64 + app.offset).div_euclid(86_400);
        let minutes = (item.ended as i64 + app.offset).rem_euclid(86_400) / 60;
        facts = facts.add(fact(
            "Arrived on",
            format!("{} {:02}:{:02}", date(day), minutes / 60, minutes % 60),
        ));
    }
    facts = facts.add(fact("From", item.site().to_owned()));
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
        .push(text::title4(item_name(line)).wrapping(Wrapping::WordOrGlyph));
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
        let mut more = settings::section()
            .add(fact("Resumes after a cut", yes_no(item.resumable)))
            .add(fact("Parts at once", item.parts.len().max(1).to_string()));
        if item.state == State::Running && item.speed > 0 {
            more = more.add(fact("Speed", fill(tr("{}/s"), &units::size(item.speed))));
        }
        column = column.push(more);
    }
    column.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        if language().is_none() {
            // 2026-12-14
            assert_eq!(date(20_801), "12/14/2026");
            assert_eq!(date(0), "1/1/1970");
            assert_eq!(time_left(61), "about 2 min left");
            assert_eq!(percent(0.999), "99%");
        }
    }
}
