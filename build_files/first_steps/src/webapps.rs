// Web apps, a tool of Control Center: a site in its own window, with its
// icon in the app list and in the dock, as on a phone. This file is the
// page; the rest is in four modules:
//   webapp_launcher.rs  ids, launcher, Firefox profile, dock pin
//   webapp_folder.rs    the "Web apps" folder of the app list
//   webapp_icons.rs     icons: fetched, framed, or a round letter
//   webapp_site.rs      reading a site: its page, name and icons
// Firefox's system policies and the parental controls apply to every
// profile. People sign in once in each web app: each has its own cookies.

use crate::common::{Back, ToastAsk, dim_caption, label, row_title, toast, tool_icon};
use crate::failure::{self, Failed, Failure};
use crate::i18n::{fill, tr};
use crate::style::{self, Mark};
use crate::webapp_folder::{restart_app_library, update_folder};
use crate::webapp_icons::{
    cache_icon, cache_paths, cached_icon, icon_missing, install_icon, set_icon, site_icons,
};
use crate::webapp_launcher::{
    WebApp, app_id, desktop_entry, firefox_installed, host, icon_file, icon_paths, installed,
    launcher, normalize, pin, profile, refresh_app_list, restart_dock, valid_id, write_profile,
};
use crate::webapp_site::{fetch, name_from_host, site_name};
use cosmic::app::Task;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings};
use cosmic::{Apply, Element, cosmic_theme, theme};
use std::path::PathBuf;

/// Tiles on a line, in a page as wide as the others beside the menu:
/// three, so that names and captions are not cut (the "+" is on the icon),
/// in low tiles, so that the page still fits without scrolling in the
/// window COSMIC opens on a 1080p screen (693 px high)
const PER_LINE: usize = 3;

/// Sites people use most, in the order of the grid: name, address, caption
pub const SITES: &[(&str, &str, &str)] = &[
    ("WhatsApp", "https://web.whatsapp.com/", "Messages"),
    ("Messenger", "https://www.messenger.com/", "Messages"),
    (
        "Instagram",
        "https://www.instagram.com/",
        "Photos and stories",
    ),
    ("Gmail", "https://mail.google.com/", "Email"),
    ("Outlook", "https://outlook.live.com/mail/", "Email"),
    ("Netflix", "https://www.netflix.com/", "Films and series"),
    ("Disney+", "https://www.disneyplus.com/", "Films and series"),
    (
        "Prime Video",
        "https://www.primevideo.com/",
        "Films and series",
    ),
    ("YouTube", "https://www.youtube.com/", "Videos"),
    ("Spotify", "https://open.spotify.com/", "Music"),
    ("Deezer", "https://www.deezer.com/", "Music"),
    (
        "Microsoft 365",
        "https://www.office.com/",
        "Word and Excel online",
    ),
    (
        "Google Docs",
        "https://docs.google.com/",
        "Texts and tables",
    ),
    ("Canva", "https://www.canva.com/", "Posters and cards"),
    ("Google Photos", "https://photos.google.com/", "Your photos"),
];

pub const TEXTS: &[&str] = &[
    "Messages",
    "Email",
    "Films and series",
    "Videos",
    "Music",
    "Word and Excel online",
    "Texts and tables",
    "Posters and cards",
    "Your photos",
    "Photos and stories",
    "Added",
    "Adding…",
    "Another site",
    "Its name and icon are found by themselves.",
    "For example wikipedia.org",
    "Add",
    "Also add to the dock",
    "Otherwise its icon shows in the dock while it is open.",
    "Remove",
    "They open in Firefox, with its protection against ads and the parental controls.",
    "{} is in your apps.",
    "Open",
    "Remove {}?",
    "Remove {}",
    "You will have to sign in again if you add it back.",
    "Cancel",
    "{} was removed.",
    "This address does not look right. Type it as in the address bar, for example wikipedia.org.",
    "Add {}",
    "{} does not answer. Check its address, then try again.",
    "Firefox is missing. Put it back in Repair.",
];

#[derive(Clone, Debug)]
pub enum Message {
    /// A site of the grid: add it, or ask before removing it
    Site(usize),
    Address(String),
    AddAddress,
    Dock(bool),
    /// Make a web app: the name of a site of the grid (None: found on the
    /// site), and its address
    Add(Option<&'static str>, String),
    /// Made, or why not: the same name and address, then the outcome
    Added(Option<&'static str>, String, Result<WebApp, Failure>),
    /// Ask before removing (its id)
    AskRemove(String),
    /// Not after all
    Keep,
    Remove(String),
    /// Removed in the background, or why not: its id, its name, the outcome
    Removed(String, Option<String>, Result<(), Failure>),
    Launch(String),
    /// It did not open
    Failed(Box<Failed<Message>>),
    Toast(ToastAsk<Message>),
    /// The web apps read again when the tool was opened, and whether some
    /// popular sites' icons are still to fetch (sent only when one or the
    /// other is news)
    Read(Vec<WebApp>, bool),
    /// A popular site's icon is in the cache (its place in SITES)
    IconCached(usize),
}

pub struct Page {
    apps: Vec<WebApp>,
    address: String,
    /// The address typed could not be read (said under it until changed)
    wrong_address: bool,
    dock: bool,
    /// Addresses being added
    adding: Vec<String>,
    /// The popular sites' icons (from the cache), in the order of SITES
    site_icons: Vec<Option<PathBuf>>,
    /// Their icons being fetched
    caching: usize,
    /// The web app (its id) whose removal waits for an answer
    asking: Option<String>,
    /// What did not work, until the window takes it for its dialog
    failed: Option<Failed<Message>>,
    /// The popular sites a child's rules keep closed, left out of the grid:
    /// they would not open (in the order of SITES)
    closed: Vec<bool>,
}

/// The popular sites a child's rules keep closed (none for an adult)
fn closed_sites() -> Vec<bool> {
    use sterenn_apps::{parental_rules::Rules, parental_sites};
    let rules = std::env::var("USER")
        .ok()
        .filter(|_| crate::tools_account::child())
        .and_then(|user| Rules::load(&user));
    SITES
        .iter()
        .map(|(_, url, _)| {
            rules.as_ref().is_some_and(|rules| {
                host(url).is_some_and(|host| parental_sites::closed(rules, host))
            })
        })
        .collect()
}

impl Page {
    pub fn new() -> Page {
        Page {
            closed: closed_sites(),
            apps: installed(),
            address: String::new(),
            wrong_address: false,
            dock: false,
            adding: Vec::new(),
            site_icons: site_icons(),
            caching: 0,
            asking: None,
            failed: None,
        }
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    /// The tool was opened: its web apps read again, and the popular sites'
    /// icons fetched from the sites themselves when not in the cache yet.
    /// All in the background: the page shows at once, with what it knew.
    pub fn opened(&mut self) -> Task<Message> {
        // (the image's screenshot test asks for no fetching: the tiles then
        // show the web symbol, whatever the sites answer)
        let fetch = self.caching == 0 && !crate::common::preview("offline");
        crate::common::read_if_changed(
            (self.apps.clone(), false),
            move || {
                update_older();
                let missing = fetch && SITES.iter().any(|(_, url, _)| icon_missing(url));
                (installed(), missing)
            },
            |(apps, missing)| Message::Read(apps, missing),
        )
    }

    /// Fetches the popular sites' icons that are not in the cache
    fn cache(&mut self) -> Task<Message> {
        if self.caching > 0 {
            return Task::none();
        }
        // Each site on its own: its tile shows its logo as soon as it came
        let tasks: Vec<Task<Message>> = SITES
            .iter()
            .enumerate()
            .filter(|(_, (_, url, _))| icon_missing(url))
            .map(|(index, &(_, url, _))| {
                Task::perform(
                    async move {
                        let _ = tokio::task::spawn_blocking(move || cache_icon(url)).await;
                    },
                    move |()| cosmic::Action::App(Message::IconCached(index)),
                )
            })
            .collect();
        self.caching = tasks.len();
        Task::batch(tasks)
    }

    /// What its tile says
    pub fn summary(&self) -> Option<String> {
        (!self.apps.is_empty()).then(|| {
            self.apps
                .iter()
                .map(|app| app.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
    }

    fn app_of(&self, url: &str) -> Option<&WebApp> {
        let id = app_id(url)?;
        self.apps.iter().find(|app| app.id == id)
    }

    fn add(&mut self, name: Option<&'static str>, url: String) -> Task<Message> {
        if !firefox_installed() {
            return toast(
                tr("Firefox is missing. Put it back in Repair.").to_owned(),
                None,
                Message::Toast,
            );
        }
        if self.adding.contains(&url) {
            return Task::none();
        }
        self.adding.push(url.clone());
        let dock = self.dock;
        let address = url.clone();
        Task::perform(
            async move {
                tokio::task::spawn_blocking(move || create(name, &url, dock))
                    .await
                    .unwrap_or_else(|error| Err(failure::local(&error.to_string())))
            },
            move |result| cosmic::Action::App(Message::Added(name, address.clone(), result)),
        )
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Site(i) => {
                let Some(&(name, url, _)) = SITES.get(i) else {
                    return Task::none();
                };
                match self.app_of(url) {
                    Some(app) => self.update(Message::AskRemove(app.id.clone())),
                    None => self.add(Some(name), url.to_owned()),
                }
            }
            Message::Address(address) => {
                self.address = address;
                self.wrong_address = false;
                Task::none()
            }
            Message::AddAddress => match normalize(&self.address) {
                Some(url) => {
                    self.address.clear();
                    self.add(None, url)
                }
                None => {
                    self.wrong_address = true;
                    Task::none()
                }
            },
            Message::Dock(on) => {
                self.dock = on;
                Task::none()
            }
            Message::Add(name, url) => self.add(name, url),
            Message::Added(name, url, result) => {
                self.apps = installed();
                self.adding.retain(|adding| *adding != url);
                match result {
                    Ok(app) => toast(
                        fill(tr("{} is in your apps."), &app.name),
                        Some((tr("Open").to_owned(), Message::Launch(app.id.clone()))),
                        Message::Toast,
                    ),
                    // The card, with why, and the same site to try again
                    Err(failure) => {
                        let site = name.unwrap_or_else(|| host(&url).unwrap_or(&url));
                        self.failed = Some(Failed::new(
                            fill(tr("Add {}"), site),
                            failure,
                            Message::Add(name, url.clone()),
                        ));
                        Task::none()
                    }
                }
            }
            Message::AskRemove(id) => {
                if self.apps.iter().any(|app| app.id == id) {
                    self.asking = Some(id);
                }
                Task::none()
            }
            Message::Keep => {
                self.asking = None;
                Task::none()
            }
            // (its Firefox profile can hold thousands of files: removed in
            // the background)
            Message::Remove(id) => {
                self.asking = None;
                let name = self
                    .apps
                    .iter()
                    .find(|app| app.id == id)
                    .map(|app| app.name.clone());
                self.apps.retain(|app| app.id != id);
                Task::perform(
                    async move {
                        let removing = id.clone();
                        let result = tokio::task::spawn_blocking(move || remove(&removing))
                            .await
                            .unwrap_or_else(|error| Err(failure::local(&error.to_string())));
                        (id, name, result)
                    },
                    |(id, name, result)| cosmic::Action::App(Message::Removed(id, name, result)),
                )
            }
            Message::Removed(id, name, result) => {
                self.apps = installed();
                match (result, name) {
                    (Ok(()), Some(name)) => {
                        toast(fill(tr("{} was removed."), &name), None, Message::Toast)
                    }
                    (Ok(()), None) => Task::none(),
                    // Its sign-ins may still be on the disk: said, and tried
                    // again from the card
                    (Err(failure), name) => {
                        let name = name.unwrap_or_else(|| id.clone());
                        self.failed = Some(Failed::new(
                            fill(tr("Remove {}"), &name),
                            failure,
                            Message::Remove(id),
                        ));
                        Task::none()
                    }
                }
            }
            Message::Read(apps, missing) => {
                self.apps = apps;
                if missing {
                    return self.cache();
                }
                Task::none()
            }
            Message::Launch(id) => {
                let file = launcher(&id);
                let name = self
                    .apps
                    .iter()
                    .find(|app| app.id == id)
                    .map_or_else(|| id.clone(), |app| app.name.clone());
                failure::launch(
                    "gio",
                    &["launch", &file.to_string_lossy()],
                    crate::common::open_title(&name),
                    Message::Launch(id),
                    Message::Failed,
                )
            }
            Message::Failed(failed) => {
                self.failed = Some(*failed);
                Task::none()
            }
            Message::IconCached(index) => {
                self.caching = self.caching.saturating_sub(1);
                if let (Some(slot), Some((_, url, _))) =
                    (self.site_icons.get_mut(index), SITES.get(index))
                {
                    *slot = cached_icon(url);
                }
                Task::none()
            }
            // (tools.rs shows it)
            Message::Toast(_) => Task::none(),
        }
    }

    /// What Escape or the back button does first (tools_view.rs): takes
    /// the question back, then empties the address typed, then goes back to
    /// Install apps
    pub fn back(&self) -> Back<Message> {
        if self.asking.is_some() {
            Back::Page(Message::Keep)
        } else if !self.address.is_empty() {
            Back::Page(Message::Address(String::new()))
        } else {
            Back::Leave
        }
    }

    /// Removing a web app loses its sign-ins: asked first, in a dialog over
    /// the window (a question in the page would push its tiles down)
    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        let id = self.asking.as_ref()?;
        let app = self.apps.iter().find(|app| app.id == *id)?;
        Some(
            widget::dialog()
                .title(fill(tr("Remove {}?"), &app.name))
                .body(tr("You will have to sign in again if you add it back."))
                .primary_action(
                    widget::button::destructive(tr("Remove")).on_press(Message::Remove(id.clone())),
                )
                .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::Keep))
                .into(),
        )
    }

    /// The names of the web apps added, in their order (Install apps' tile
    /// shows them)
    pub fn names(&self) -> Vec<String> {
        self.apps.iter().map(|app| app.name.clone()).collect()
    }

    pub fn view(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing { space_s, .. } = theme::spacing();
        // The popular sites, then the other web apps, three per line
        let mut tiles: Vec<Element<'_, Message>> = SITES
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.closed.get(*i).copied().unwrap_or(false))
            .map(|(i, &(name, url, caption))| {
                let app = self.app_of(url);
                let adding = self.adding.iter().any(|adding| adding == url);
                let caption = if adding {
                    tr("Adding…").to_owned()
                } else if app.is_some() {
                    tr("Added").to_owned()
                } else {
                    tr(caption).to_owned()
                };
                let icon = app
                    .and_then(|app| icon_file(&app.id))
                    .or_else(|| self.site_icons.get(i).cloned().flatten());
                let mark = match (adding, app.is_some()) {
                    (true, _) => Mark::Working,
                    (false, true) => Mark::Done,
                    (false, false) => Mark::Add,
                };
                tile(
                    name.to_owned(),
                    caption,
                    icon,
                    mark,
                    (!adding).then_some(Message::Site(i)),
                )
            })
            .collect();
        tiles.extend(
            self.apps
                .iter()
                .filter(|app| {
                    !SITES
                        .iter()
                        .any(|(_, url, _)| app_id(url).as_deref() == Some(&app.id))
                })
                .map(|app| {
                    tile(
                        app.name.clone(),
                        host(&app.url).unwrap_or(&app.url).to_owned(),
                        icon_file(&app.id),
                        Mark::Done,
                        Some(Message::AskRemove(app.id.clone())),
                    )
                }),
        );
        tiles.extend(
            self.adding
                .iter()
                .filter(|url| !SITES.iter().any(|(_, site, _)| site == *url))
                .map(|url| {
                    tile(
                        host(url).unwrap_or(url).to_owned(),
                        tr("Adding…").to_owned(),
                        None,
                        Mark::Working,
                        None,
                    )
                }),
        );
        // (the gaps of Install apps' tiles)
        let space_xs = theme::spacing().space_xs;
        let mut grid =
            widget::column::with_capacity(tiles.len().div_ceil(PER_LINE)).spacing(space_xs);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let mut line = widget::row::with_capacity(PER_LINE).spacing(space_xs);
            let mut count = 0;
            for tile in tiles.by_ref().take(PER_LINE) {
                line = line.push(tile);
                count += 1;
            }
            for _ in count..PER_LINE {
                line = line.push(widget::space::horizontal().width(Length::Fill));
            }
            grid = grid.push(line);
        }

        // Another site: its address
        let address_ok = normalize(&self.address).is_some();
        let other = settings::item_row(vec![
            label(
                tr("Another site"),
                tr("Its name and icon are found by themselves.").to_owned(),
            ),
            crate::style::text_field(tr("For example wikipedia.org"), &self.address)
                .on_input(Message::Address)
                .on_submit(|_| Message::AddAddress)
                .width(Length::Fixed(200.0))
                .into(),
            widget::button::suggested(tr("Add"))
                .on_press_maybe(address_ok.then_some(Message::AddAddress))
                .into(),
        ])
        .spacing(space_s);
        let dock = crate::common::switch_row(
            settings::item_row(vec![
                label(
                    tr("Also add to the dock"),
                    tr("Otherwise its icon shows in the dock while it is open.").to_owned(),
                ),
                widget::toggler(self.dock).on_toggle(Message::Dock).into(),
            ])
            .spacing(space_s),
            tr("Also add to the dock"),
            Some(Message::Dock(!self.dock)),
        );
        widget::column::with_capacity(4)
            .spacing(space_s)
            .push(grid)
            .push(
                settings::section()
                    .add(crate::common::with_field_error(
                        other,
                        self.wrong_address.then(|| {
                            tr("This address does not look right. Type it as in the address bar, for example wikipedia.org.")
                        }),
                    ))
                    .add(dock),
            )
            .push(
                dim_caption(tr(
                    "They open in Firefox, with its protection against ads and the parental controls.",
                ))
                .wrapping(Wrapping::Word),
            )
            .into()
    }
}

/// A site's tile: its icon (a globe while it has none) with a quiet "+"
/// on its corner, a spinner while it is added, a green tick once added
/// (style::mark), then its name and a caption, which have the rest of the
/// tile
fn tile<'a>(
    name: String,
    caption: String,
    icon: Option<PathBuf>,
    mark: Mark,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let space_s = theme::spacing().space_s;
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let added = mark == Mark::Done;
    let icon: Element<'a, Message> = match icon {
        Some(file) => widget::icon(widget::icon::from_path(file)).size(32).into(),
        None => tool_icon("web-browser-symbolic", 32),
    };
    widget::row::with_capacity(3)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(style::marked(icon, style::mark(mark, added)))
        .push(
            widget::column::with_capacity(2)
                .spacing(2)
                .push(row_title(name.clone()).ellipsize(one_line))
                .push(dim_caption(caption.clone()).ellipsize(one_line))
                .width(Length::Fill)
                .clip(true),
        )
        .padding([0, space_s])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(style::tile_style(added))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(54.0))
        .name(name)
        .description(caption)
        .on_press_maybe(on_press)
        .into()
}

/// Why a site of an address typed by the person gave no page: no network
/// (`online`: false when the computer is known to be offline), else the
/// address, most likely mistyped
fn no_answer(url: &str, online: Option<bool>) -> Failure {
    if online == Some(false) {
        return Failure {
            cause: failure::Cause::Offline,
            details: format!("{url}: no answer"),
        };
    }
    failure::known(fill(
        tr("{} does not answer. Check its address, then try again."),
        host(url).unwrap_or(url),
    ))
}

/// Makes a web app: its icon, its profile, its launcher; maybe pins it to
/// the dock. The error is why it could not be made, for the card.
fn create(name: Option<&str>, url: &str, dock: bool) -> Result<WebApp, Failure> {
    // (a file that could not be written: which one, and why)
    fn fail(path: &std::path::Path) -> impl Fn(std::io::Error) -> Failure + '_ {
        move |error| failure::local(&format!("{}: {error}", path.display()))
    }
    let id = app_id(url).ok_or_else(|| no_answer(url, Some(true)))?;
    let page = fetch(url);
    // A site we do not know must answer (a typing mistake otherwise)
    if name.is_none() && page.is_none() {
        return Err(no_answer(url, crate::network::online()));
    }
    let name = match name {
        Some(name) => name.to_owned(),
        None => page
            .as_ref()
            .and_then(|(html, _)| site_name(html))
            .unwrap_or_else(|| name_from_host(host(url).unwrap_or(url))),
    };
    let base = page
        .as_ref()
        .map_or_else(|| url.to_owned(), |(_, final_url)| final_url.clone());
    let launcher_file = launcher(&id);
    install_icon(
        &id,
        &name,
        url,
        page.as_ref().map(|(html, _)| html.as_str()),
        &base,
    )
    .map_err(|error| failure::local(&format!("{id} (icon): {error}")))?;
    let profile = profile(&id);
    write_profile(&profile).map_err(fail(&profile))?;
    if let Some(dir) = launcher_file.parent() {
        std::fs::create_dir_all(dir).map_err(fail(dir))?;
    }
    crate::system::write_whole(&launcher_file, desktop_entry(&id, &name, url, &profile))
        .map_err(fail(&launcher_file))?;
    if dock {
        pin(&id, true);
    }
    // The app list and the dock read the new launcher
    refresh_app_list();
    if dock {
        restart_dock();
    }
    if update_folder() {
        restart_app_library();
    }
    Ok(WebApp {
        id,
        name,
        url: url.to_owned(),
    })
}

/// Removes a web app: launcher, icon, profile (its sign-ins), dock pin
fn remove(id: &str) -> Result<(), Failure> {
    // (an id names folders that are deleted: only this tool's own)
    if !valid_id(id) {
        return Ok(());
    }
    // Gone already counts as removed; the icons are only pictures
    let gone = |path: &std::path::Path, result: std::io::Result<()>| match result {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(failure::local(&format!("{}: {error}", path.display())))
        }
        _ => Ok(()),
    };
    let launcher = launcher(id);
    let launcher_gone = gone(&launcher, std::fs::remove_file(&launcher));
    for icon in icon_paths(id) {
        let _ = std::fs::remove_file(icon);
    }
    let profile = profile(id);
    let profile_gone = gone(&profile, std::fs::remove_dir_all(&profile));
    pin(id, false);
    if update_folder() {
        restart_app_library();
    }
    launcher_gone.and(profile_gone)
}

/// What web apps made by an older version lack, made once per account
/// (a number in ~/.local/state/sterenn/web-apps): 2 = the folder's category,
/// framed icons, the site's own logo when the cache now has it;
/// 3 = the grid sites without a logo are asked again (a new way to get it);
/// 4 = the App Library starts again once, to show a folder written while it
/// ran; 5 = the grid sites' logos fetched again (quick icons first)
const WEB_APPS_VERSION: &str = "5";

/// Brings web apps made by an older version up to date: launcher with the
/// folder's category and the current keys, framed icon (the site's cached
/// logo when there is one), the folder. Runs when Tools starts and in
/// housekeeping, so people do not have to open the page.
pub fn update_older() {
    let state = crate::system::xdg("XDG_STATE_HOME", ".local/state").join("sterenn/web-apps");
    let done = std::fs::read_to_string(&state).is_ok_and(|v| v.trim() == WEB_APPS_VERSION);
    let apps = installed();
    let restart = !done && !apps.is_empty();
    if !done {
        // (logos and "no logo" marks of an older version)
        if let Some([png, _, _]) = SITES.first().and_then(|(_, url, _)| cache_paths(url))
            && let Some(cache) = png.parent()
        {
            let _ = std::fs::remove_dir_all(cache);
        }
        for app in &apps {
            let file = launcher(&app.id);
            let entry = desktop_entry(&app.id, &app.name, &app.url, &profile(&app.id));
            if std::fs::read_to_string(&file).is_ok_and(|content| content != entry) {
                let _ = crate::system::write_whole(&file, entry);
            }
            let source = cached_icon(&app.url).or_else(|| icon_file(&app.id));
            if let Some(source) = source {
                let _ = set_icon(&app.id, &source);
            }
        }
        if !apps.is_empty() {
            refresh_app_list();
        }
        if let Some(dir) = state.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&state, WEB_APPS_VERSION);
    }
    if update_folder() || restart {
        restart_app_library();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use failure::Cause;

    /// A site that gives no page: the connection when the computer is
    /// offline, else its address, in words (not "something unexpected", and
    /// nothing to report)
    #[test]
    fn says_why_a_site_did_not_answer() {
        let url = "https://exampel.org/mail";
        assert_eq!(no_answer(url, Some(false)).cause, Cause::Offline);
        for online in [Some(true), None] {
            let failure = no_answer(url, online);
            let said = fill(
                tr("{} does not answer. Check its address, then try again."),
                "exampel.org",
            );
            assert_eq!(failure.cause, Cause::Known(said));
            assert_eq!(failure.details, "");
        }
    }
}
