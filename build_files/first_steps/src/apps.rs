// The kinds of apps Sterenn OS offers to install without a terminal, the
// same in the first steps tour and in Control Center (Install apps): the
// same categories in the same order, as tiles that open a list to tick.
// Nothing is ticked in advance: a ticked box is an app installed, or one the
// person chose. The recommended apps, for each need the ones most used on
// Linux, carry a star. Everything comes from Flathub, except the developer
// tools (Homebrew, devtools.rs) and GeForce NOW (NVIDIA's own repository,
// flatpaks.rs).
//
// The order goes from everyday use to the more specialised: office,
// messaging, the web apps tile and the browsers, passwords, creating,
// games and school, then development.

use crate::devtools::{self, BITWARDEN, DEV_TOOLS, DevTool, ToolKind};
use crate::i18n::{fill, tr};
use crate::style::dim_caption;
use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, Wrapping};
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, theme};
use std::collections::BTreeSet;

const fn flatpak(name: &'static str, app: &'static str) -> DevTool {
    DevTool {
        name,
        kind: ToolKind::Flatpak(app),
    }
}

pub struct Category {
    pub title: &'static str,
    /// A few of its apps, under the title of its tile
    pub caption: &'static str,
    /// Symbolic icon of the icon theme
    pub icon: &'static str,
    /// Its apps, by group: a heading, then the apps
    pub groups: &'static [(&'static str, &'static [DevTool])],
    /// The apps with a star: the ones most used on Linux for that need, all
    /// free of charge (never ticked for the person)
    pub recommended: &'static [&'static str],
    /// The line under the list, when there is something to add. In Tools,
    /// a line on how the list works comes before it
    pub note: &'static str,
    /// Said once the apps are installed (Tools)
    pub done: &'static str,
}

/// How the lists of Tools work (the tour only installs)
pub const TICK_NOTE: &str = "Tick the ones you want, untick the ones to remove.";

pub const CATEGORIES: &[Category] = &[
    Category {
        title: "Office",
        caption: "LibreOffice, OnlyOffice…",
        icon: "x-office-document-symbolic",
        groups: &[
            (
                "Office suites",
                &[
                    flatpak("LibreOffice", "org.libreoffice.LibreOffice"),
                    flatpak("OnlyOffice", "org.onlyoffice.desktopeditors"),
                ],
            ),
            (
                "PDF files",
                &[flatpak(
                    "PDF Arranger",
                    "com.github.jeromerobert.pdfarranger",
                )],
            ),
        ],
        recommended: &["LibreOffice"],
        note: "LibreOffice and OnlyOffice open and save Word, Excel and PowerPoint files.",
        done: "Your office apps are ready.",
    },
    Category {
        title: "Email, chat and video calls",
        caption: "Thunderbird, Signal, Telegram…",
        icon: "user-available-symbolic",
        groups: &[
            (
                "Email",
                &[
                    flatpak("Thunderbird", THUNDERBIRD_APP),
                    flatpak("Evolution", "org.gnome.Evolution"),
                    flatpak("Geary", "org.gnome.Geary"),
                ],
            ),
            (
                "Messaging",
                &[
                    flatpak("Signal", "org.signal.Signal"),
                    flatpak("Telegram", "org.telegram.desktop"),
                    flatpak("Element", "im.riot.Riot"),
                ],
            ),
            ("Video calls", &[flatpak("Zoom", "us.zoom.Zoom")]),
        ],
        // (Thunderbird comes with Sterenn OS: ticked and gray, KEPT)
        recommended: &["Signal"],
        note: "Evolution: for an Outlook or Exchange account from work, calendar included.",
        done: "Your messaging apps are ready.",
    },
    Category {
        title: "Browsers",
        caption: "Chrome, Edge, Brave, Vivaldi…",
        icon: "applications-internet-symbolic",
        groups: &[
            (
                "Best known",
                &[
                    flatpak("Firefox", FIREFOX_APP),
                    flatpak("Chrome", "com.google.Chrome"),
                    flatpak("Edge", "com.microsoft.Edge"),
                ],
            ),
            (
                "And also",
                &[
                    flatpak("Brave", "com.brave.Browser"),
                    flatpak("Vivaldi", "com.vivaldi.Vivaldi"),
                    flatpak("Chromium", "org.chromium.Chromium"),
                ],
            ),
        ],
        // Firefox comes with Sterenn OS: ticked and gray (KEPT)
        recommended: &["Firefox"],
        note: "Links open in Firefox. To change that: Settings → Applications → Default applications.",
        done: "Your browsers are ready.",
    },
    Category {
        title: "Passwords",
        caption: "Bitwarden, Secrets, KeePassXC",
        icon: "dialog-password-symbolic",
        groups: &[
            ("Synced with your phone", &[flatpak("Bitwarden", BITWARDEN)]),
            (
                "Only on this computer",
                &[
                    flatpak("Secrets", "org.gnome.World.Secrets"),
                    flatpak("KeePassXC", "org.keepassxc.KeePassXC"),
                ],
            ),
        ],
        recommended: &["Bitwarden"],
        note: "Bitwarden: a free account, on this computer, your phone and in Firefox. Secrets and KeePassXC: an encrypted file, no account.",
        done: "Your password manager is ready.",
    },
    Category {
        title: "Graphics and photos",
        caption: "GIMP, Inkscape, Krita…",
        icon: "applications-graphics-symbolic",
        groups: &[
            (
                "Drawing and editing",
                &[
                    flatpak("GIMP", "org.gimp.GIMP"),
                    flatpak("Inkscape", "org.inkscape.Inkscape"),
                    flatpak("Krita", "org.kde.krita"),
                ],
            ),
            (
                "Photos",
                &[
                    flatpak("darktable", "org.darktable.Darktable"),
                    flatpak("Shotwell", "org.gnome.Shotwell"),
                ],
            ),
            (
                "And also",
                &[
                    flatpak("Blender", "org.blender.Blender"),
                    flatpak("Scribus", "net.scribus.Scribus"),
                ],
            ),
        ],
        recommended: &["GIMP", "Inkscape", "Krita"],
        note: "",
        done: "Your graphics apps are ready.",
    },
    Category {
        title: "Videos and streaming",
        caption: "OBS Studio, Kdenlive, Audacity…",
        icon: "camera-video-symbolic",
        groups: &[
            (
                "Video",
                &[
                    flatpak("OBS Studio", "com.obsproject.Studio"),
                    flatpak("Kdenlive", "org.kde.kdenlive"),
                    flatpak("Shotcut", "org.shotcut.Shotcut"),
                    flatpak("HandBrake", "fr.handbrake.ghb"),
                ],
            ),
            ("Sound", &[flatpak("Audacity", "org.audacityteam.Audacity")]),
        ],
        recommended: &["OBS Studio", "Kdenlive", "Audacity"],
        note: "",
        done: "Your video apps are ready.",
    },
    Category {
        title: "Games",
        caption: "Steam, Heroic, GeForce NOW…",
        icon: "input-gaming-symbolic",
        groups: &[
            (
                "Stores",
                &[
                    flatpak("Steam", "com.valvesoftware.Steam"),
                    flatpak("Heroic", "com.heroicgameslauncher.hgl"),
                    flatpak("Lutris", "net.lutris.Lutris"),
                ],
            ),
            // Games that run on NVIDIA's servers (Fortnite too): a modest
            // computer is enough
            ("Cloud gaming", &[flatpak("GeForce NOW", GEFORCE_NOW_APP)]),
            (
                "Windows games",
                &[
                    flatpak("Bottles", "com.usebottles.bottles"),
                    flatpak("ProtonPlus", "com.vysp3r.ProtonPlus"),
                ],
            ),
            (
                "And also",
                &[
                    flatpak("RetroArch", "org.libretro.RetroArch"),
                    flatpak("Prism Launcher", "org.prismlauncher.PrismLauncher"),
                    flatpak("Discord", "com.discordapp.Discord"),
                ],
            ),
        ],
        recommended: &["Steam", "Heroic"],
        note: "Removing an app keeps your games and saves. Fortnite: with GeForce NOW.",
        done: "Your game apps are ready.",
    },
    Category {
        title: "School and science",
        caption: "GCompris, GeoGebra, Anki…",
        icon: "applications-science-symbolic",
        groups: &[
            (
                "For children",
                &[
                    flatpak("GCompris", "org.kde.gcompris"),
                    flatpak("Tux Paint", "org.tuxpaint.Tuxpaint"),
                ],
            ),
            (
                "Science",
                &[
                    flatpak("Stellarium", "org.stellarium.Stellarium"),
                    flatpak("GeoGebra", "org.geogebra.GeoGebra"),
                    flatpak("Kalzium", "org.kde.kalzium"),
                ],
            ),
            ("Studying", &[flatpak("Anki", "net.ankiweb.Anki")]),
        ],
        recommended: &["GCompris", "Stellarium", "GeoGebra"],
        note: "",
        done: "Your school apps are ready.",
    },
    Category {
        title: "Development",
        caption: "VS Code, Docker, Zed, Neovim…",
        icon: "utilities-terminal-symbolic",
        groups: DEV_TOOLS,
        // Containers, a window to manage them, and an editor
        recommended: &["Docker", "Podman Desktop", "VS Code"],
        note: "Lima: ujust install-dev-tools, in a terminal.",
        done: "The developer tools are ready.",
    },
];

/// The category of the developer tools: its apps are numbered as
/// devtools::dev_tools()
pub const DEVELOPMENT: usize = 8;
/// The Games list (the guide's screenshot of a list)
pub const GAMES: usize = 6;
/// The password managers: Bitwarden's Firefox extension follows Bitwarden
pub const PASSWORDS: usize = 3;
/// The browsers: Firefox first, already there
pub const BROWSERS: usize = 2;

/// NVIDIA supports GeForce NOW on its own cards with X11 alone, which COSMIC
/// does not have. It may still work: the app stays in the list
const GEFORCE_NOW_NOTE: &str = "NVIDIA does not support GeForce NOW on this kind of desktop with its own graphics cards: try it for free first.";

/// What is said under the list of a category, translated, on a computer with
/// an NVIDIA card or without
pub fn category_notes(n: usize, nvidia: bool) -> impl Iterator<Item = &'static str> {
    [
        Some(CATEGORIES[n].note).filter(|note| !note.is_empty()),
        (n == GAMES && nvidia).then_some(GEFORCE_NOW_NOTE),
    ]
    .into_iter()
    .flatten()
    .map(tr)
}

/// The width of a group's name, on the left of its apps
pub const HEADING: f32 = 130.0;

/// What each app is, in a few words under its name: enough to choose one
/// without knowing it (Heroic, Bottles, Anki…). One line in every language
/// (tools' tests). Not the developer tools (checklist).
pub const WHAT: &[(&str, &str)] = &[
    ("LibreOffice", "Text, spreadsheets, slides"),
    ("OnlyOffice", "Looks like Microsoft Office"),
    ("PDF Arranger", "Merge and sort PDF pages"),
    ("Thunderbird", "Email, calendar, contacts"),
    ("Evolution", "For Outlook and Exchange"),
    ("Geary", "Simple, light email"),
    ("Signal", "Private messaging"),
    ("Telegram", "Messages, groups, channels"),
    ("Element", "Group chats"),
    ("Zoom", "Video meetings"),
    ("Firefox", "Mozilla’s browser"),
    ("Chrome", "Google’s browser"),
    ("Edge", "Microsoft’s browser"),
    ("Brave", "Blocks ads and trackers"),
    ("Vivaldi", "Many settings to adjust"),
    ("Chromium", "Chrome without Google"),
    ("Bitwarden", "On every device, free"),
    ("Secrets", "Simple and clear"),
    ("KeePassXC", "Many options"),
    ("GIMP", "Edit and retouch photos"),
    ("Inkscape", "Drawings, logos, posters"),
    ("Krita", "Digital painting"),
    ("darktable", "Develop RAW photos"),
    ("Shotwell", "Sort and view your photos"),
    ("Blender", "3D and animation"),
    ("Scribus", "Page layout, flyers"),
    ("OBS Studio", "Screen recording, streaming"),
    ("Kdenlive", "Video editing"),
    ("Shotcut", "Simple video editing"),
    ("HandBrake", "Convert videos"),
    ("Audacity", "Record and edit sound"),
    ("Steam", "The big game store"),
    ("Heroic", "Epic, GOG, Amazon games"),
    ("Lutris", "All your games in one place"),
    ("GeForce NOW", "Play without a gaming PC"),
    ("Bottles", "Windows games and apps"),
    ("ProtonPlus", "For more Windows games"),
    ("RetroArch", "Games from old consoles"),
    ("Prism Launcher", "Minecraft (Java Edition)"),
    ("Discord", "Chat while you play"),
    ("GCompris", "Learning games, ages 2–10"),
    ("Tux Paint", "Drawing for little ones"),
    ("Stellarium", "Explore the night sky"),
    ("GeoGebra", "Geometry and functions"),
    ("Kalzium", "Periodic table"),
    ("Anki", "Flashcards to memorize"),
];

/// What an app is (WHAT)
pub fn what(name: &str) -> Option<&'static str> {
    WHAT.iter()
        .find(|(app, _)| *app == name)
        .map(|(_, what)| *what)
}

/// Firefox's and Thunderbird's Flatpaks
pub const FIREFOX_APP: &str = "org.mozilla.firefox";
pub const THUNDERBIRD_APP: &str = "org.mozilla.thunderbird";
/// Not on Flathub: from NVIDIA's own repository (flatpaks.rs)
pub const GEFORCE_NOW_APP: &str = "com.nvidia.geforcenow";

/// Apps that come with Sterenn OS (first-boot apps) and stay: once
/// installed, their box stays ticked and gray in the lists of Tools too
/// (the web apps run in Firefox), and they do not count as apps the person
/// chose (the tile still shows its usual caption)
pub const KEPT: &[&str] = &[FIREFOX_APP, THUNDERBIRD_APP];

/// Said under a list of Tools that has one of them (in more.rs's texts)
pub const KEPT_NOTE: &str = "Ticked and gray: comes with Sterenn OS.";

/// What the star next to an app means, under every list
pub const STAR_NOTE: &str = "Recommended: the most used on Linux.";
const STAR: &str = "starred-symbolic";

/// Whether an app stays once installed (KEPT)
pub fn kept(tool: &DevTool) -> bool {
    matches!(tool.kind, ToolKind::Flatpak(app) if KEPT.contains(&app))
}

/// Some apps of a category (numbers of tools()) without the KEPT ones
pub fn without_kept(category: &Category, apps: &BTreeSet<usize>) -> BTreeSet<usize> {
    category
        .tools()
        .enumerate()
        .filter(|(i, tool)| apps.contains(i) && !kept(tool))
        .map(|(i, _)| i)
        .collect()
}

/// The web apps tile: among the tiles of the categories, after the
/// messaging apps (WhatsApp has no Linux app: its web app is the way), it
/// opens the Web apps tool of Control Center
pub const WEB_APPS_AT: usize = 2;
pub const WEB_APPS_TITLE: &str = "Web apps";
pub const WEB_APPS_CAPTION: &str = "WhatsApp, Netflix, Gmail…";
pub const WEB_APPS_ICON: &str = "web-browser-symbolic";

/// Said under the developer tools while Homebrew is not there, or is
/// another account's (devtools.rs)
const NO_BREW: &str = "Homebrew is not ready yet: only apps from Flathub for now.";
const NOT_OUR_BREW: &str = "Homebrew belongs to another account: only apps from Flathub here.";

impl Category {
    /// Its apps, numbered in the order of the groups
    pub fn tools(&self) -> impl Iterator<Item = &'static DevTool> + use<> {
        self.groups.iter().flat_map(|(_, tools)| tools.iter())
    }

    /// The names of some of its apps (numbers of tools())
    pub fn names(&self, apps: &BTreeSet<usize>) -> String {
        self.tools()
            .enumerate()
            .filter(|(i, _)| apps.contains(i))
            .map(|(_, tool)| tool.name)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// Every text of the categories, for the translation checks
pub fn texts() -> Vec<&'static str> {
    let mut texts = vec![
        "Chosen: {}",
        "Installed: {}",
        "Recommended",
        STAR_NOTE,
        NO_BREW,
        NOT_OUR_BREW,
        GEFORCE_NOW_NOTE,
        WEB_APPS_TITLE,
        WEB_APPS_CAPTION,
    ];
    texts.extend(WHAT.iter().map(|(_, what)| *what));
    for category in CATEGORIES {
        texts.extend([category.title, category.caption, category.done]);
        texts.extend(Some(category.note).filter(|note| !note.is_empty()));
        texts.extend(category.groups.iter().map(|(heading, _)| *heading));
    }
    let mut seen = BTreeSet::new();
    texts.retain(|text| seen.insert(*text));
    texts
}

/// What a tile says under its title, on one line
#[derive(Clone, Debug, PartialEq)]
pub enum Says {
    /// Words: a few of its apps, the apps chosen, what is being installed
    Words(String),
    /// The names of its apps already on the computer, after a green tick
    There(String),
}

impl Says {
    /// The whole sentence, which a screen reader says
    pub fn sentence(&self) -> String {
        match self {
            Says::Words(words) => words.clone(),
            Says::There(names) => fill(tr("Installed: {}"), names),
        }
    }
}

/// What a tile says under its title: the apps chosen, else the apps
/// installed (not counting those that come with Sterenn OS), else a few of
/// its apps
pub fn tile_caption(
    category: &Category,
    chosen: &BTreeSet<usize>,
    installed: &BTreeSet<usize>,
) -> Says {
    let new: BTreeSet<usize> = chosen.difference(installed).copied().collect();
    let installed = without_kept(category, installed);
    if !new.is_empty() {
        Says::Words(fill(tr("Chosen: {}"), &category.names(&new)))
    } else if !installed.is_empty() {
        Says::There(category.names(&installed))
    } else {
        Says::Words(tr(category.caption).to_owned())
    }
}

/// A category's tile: its symbol, title and caption, and an arrow, as one
/// button that opens its list
pub fn tile<'a, M: Clone + 'static>(
    category: &'static Category,
    says: Says,
    on_press: Option<M>,
) -> Element<'a, M> {
    any_tile(category.icon, category.title, says, false, on_press)
}

/// A category's tile while its apps are installed: a spinner in place of
/// the arrow, as on the menu's rows
pub fn working_tile<'a, M: Clone + 'static>(
    category: &'static Category,
    caption: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    any_tile(
        category.icon,
        category.title,
        Says::Words(caption),
        true,
        on_press,
    )
}

/// The web apps tile, in the place WEB_APPS_AT among the categories' tiles:
/// the names of the web apps added (web_apps::names), else a few sites
pub fn with_web_apps<'a, M: Clone + 'static>(
    mut tiles: Vec<Element<'a, M>>,
    added: &[String],
    on_press: Option<M>,
) -> Vec<Element<'a, M>> {
    let says = if added.is_empty() {
        Says::Words(tr(WEB_APPS_CAPTION).to_owned())
    } else {
        Says::There(added.join(", "))
    };
    let tile = any_tile(WEB_APPS_ICON, WEB_APPS_TITLE, says, false, on_press);
    tiles.insert(WEB_APPS_AT.min(tiles.len()), tile);
    tiles
}

fn any_tile<'a, M: Clone + 'static>(
    icon: &'static str,
    title: &'static str,
    says: Says,
    working: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let cosmic::cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    // One line under the title, cut with an ellipsis: the tile keeps its
    // height however many apps there are
    let one_line = Ellipsize::End(EllipsizeHeightLimit::Lines(1));
    let caption = says.sentence();
    let under: Element<'a, M> = match says {
        Says::Words(words) => dim_caption(words).ellipsize(one_line).into(),
        Says::There(names) => widget::row::with_capacity(2)
            .spacing(space_xxs)
            .align_y(Alignment::Center)
            .push(crate::style::done_tick())
            .push(dim_caption(names).ellipsize(one_line))
            .into(),
    };
    let lines = widget::column::with_capacity(2)
        .spacing(2)
        .push(text::heading(tr(title)))
        .push(under)
        .width(Length::Fill);
    let end: Element<'a, M> = if working {
        widget::progress_bar::indeterminate_circular()
            .size(16.0)
            .into()
    } else {
        crate::style::symbol("go-next-symbolic", 16).into()
    };
    // (12 px before the chevron, as in the lists' rows)
    let text_and_end = widget::row::with_capacity(2)
        .spacing(space_xs)
        .align_y(Alignment::Center)
        .push(lines)
        .push(end);
    widget::row::with_capacity(2)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(crate::style::symbol(icon, 24))
        .push(text_and_end)
        // Aligned with the icons and buttons of the settings rows
        .padding([0, space_m])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(crate::style::tile_style(false))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(56.0))
        .name(tr(title))
        .description(caption)
        .on_press_maybe(on_press)
        .into()
}

/// Tiles in two columns, or in one where two would cut their texts (a
/// window on half of a small screen)
pub fn grid<'a, M: 'static>(tiles: Vec<Element<'a, M>>) -> Element<'a, M> {
    crate::columns::two_or_one(tiles, TILE_MIN_WIDTH, theme::spacing().space_xs.into())
}

/// The narrowest a tile is: two side by side only if both get this much
pub const TILE_MIN_WIDTH: f32 = 310.0;

/// The room a tile's title has on one line at its narrowest: its width
/// less the paddings (24 each side), the symbol (24), the arrow (16) and
/// the spaces between them (16 each)
pub const TILE_TITLE_ROOM: f32 = TILE_MIN_WIDTH - 2.0 * 24.0 - 24.0 - 16.0 - 2.0 * 16.0;

/// A category's apps by group, each with its checkbox and what it is in a
/// few words: the group's name on the left, its apps in two columns on the
/// right. The developer tools, known by their names, have no words (two
/// columns too: their long names wrapped in three). `can_tick` says
/// whether an app's box can change (numbers of Category::tools()).
pub fn checklist<'a, M: Clone + 'static>(
    category: &'static Category,
    ticked: &BTreeSet<usize>,
    can_tick: impl Fn(usize, &DevTool) -> bool,
    on_tick: impl Fn(usize, bool) -> M,
) -> Vec<Element<'a, M>> {
    let cosmic::cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let described = category.tools().all(|tool| what(tool.name).is_some());
    let columns = 2;
    let mut rows = Vec::with_capacity(category.groups.len());
    let mut next = 0;
    for (heading, tools) in category.groups {
        let mut cells: Vec<Element<'a, M>> = Vec::new();
        for tool in tools.iter() {
            let i = next;
            next += 1;
            let on = ticked.contains(&i);
            let enabled = can_tick(i, tool);
            let checkbox = widget::checkbox(on).on_toggle_maybe(enabled.then(|| {
                let tick = on_tick(i, !on);
                move |_| tick.clone()
            }));
            // The app's name ticks the box too, and the keyboard reaches it.
            // A recommended app: its star, said to screen readers too.
            // (On the name's last line when a long name wraps)
            let star = category.recommended.contains(&tool.name);
            // (an app that cannot be ticked now: its name dimmed too)
            let name: Element<'a, M> = if enabled {
                text::body(tool.name).into()
            } else {
                crate::style::dim_text(tool.name).into()
            };
            let name = widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::End)
                .push(name)
                .push_maybe(star.then(|| {
                    crate::style::symbol(STAR, 12)
                        .apply(widget::container)
                        .padding([0, 0, 4, 0])
                }));
            let words = what(tool.name).map(tr);
            let label = widget::column::with_capacity(2)
                .push(name)
                .push_maybe(words.map(|words| dim_caption(words).wrapping(Wrapping::Word)));
            // 32 px high at least, as every button. 40 with words (more
            // when a long name wraps)
            let cell = crate::style::at_least(
                widget::row::with_capacity(2)
                    .spacing(space_xxs)
                    .align_y(Alignment::Center)
                    .push(checkbox)
                    .push(label)
                    .into(),
                widget::space::vertical()
                    .height(if described { 40 } else { 32 })
                    .into(),
            );
            // (said to screen readers: its name, what it is, the star)
            let mut name = String::from(tool.name);
            for more in words.into_iter().chain(star.then(|| tr("Recommended"))) {
                name.push_str(", ");
                name.push_str(more);
            }
            cells.push(
                crate::style::switch_row(cell, name, enabled.then(|| on_tick(i, !on)))
                    .apply(widget::container)
                    .width(Length::FillPortion(1))
                    .into(),
            );
        }
        let mut lines = widget::column::with_capacity(cells.len().div_ceil(columns))
            .spacing(space_xxs)
            .width(Length::Fill);
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let mut line = widget::row::with_capacity(columns).spacing(space_s);
            let mut count = 0;
            for cell in cells.by_ref().take(columns) {
                line = line.push(cell);
                count += 1;
            }
            // (the last line's empty places, so that every column keeps its
            // width)
            for _ in count..columns {
                line = line.push(widget::space::horizontal().width(Length::FillPortion(1)));
            }
            lines = lines.push(line);
        }
        rows.push(
            widget::row::with_capacity(2)
                .spacing(space_s)
                .push(
                    text::heading(tr(heading))
                        .wrapping(Wrapping::Word)
                        .width(Length::Fixed(HEADING)),
                )
                .push(lines)
                .padding([space_xxs, space_s])
                .into(),
        );
    }
    rows
}

/// What is said under a list: the star's meaning first, after the star
/// itself, then the other notes
pub fn notes<'a, M: 'static>(notes: &[&str]) -> Element<'a, M> {
    let mut text = String::from(tr(STAR_NOTE));
    for note in notes {
        text.push(' ');
        text.push_str(note);
    }
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(
            // On the first line of the text
            crate::style::symbol(STAR, 12)
                .apply(widget::container)
                .padding([3, 0, 0, 0]),
        )
        .push(crate::style::caption(text).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// Why this account cannot install Homebrew's tools
pub fn no_brew() -> &'static str {
    if std::path::Path::new(devtools::BREW).exists() {
        NOT_OUR_BREW
    } else {
        NO_BREW
    }
}

/// Whether this account can install an app now: Homebrew's need a Homebrew
/// of its own
pub fn available(tool: &DevTool) -> bool {
    matches!(tool.kind, ToolKind::Flatpak(_)) || devtools::brew_is_ours()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_hold_together() {
        assert_eq!(CATEGORIES[DEVELOPMENT].title, "Development");
        assert_eq!(CATEGORIES[GAMES].title, "Games");
        assert!(std::ptr::eq(CATEGORIES[DEVELOPMENT].groups, DEV_TOOLS));
        assert!(
            CATEGORIES[PASSWORDS]
                .tools()
                .any(|tool| tool.kind == ToolKind::Flatpak(BITWARDEN))
        );
        // The browsers' list starts with Firefox, which stays
        let firefox = CATEGORIES[BROWSERS].tools().next().unwrap();
        assert!(kept(firefox));
        assert_eq!(CATEGORIES[BROWSERS].recommended, &["Firefox"]);
        // Thunderbird too, with the messaging apps
        assert!(CATEGORIES[1].tools().any(kept));
        let mut apps = BTreeSet::new();
        for category in CATEGORIES {
            // Every app says what it is, but the developer tools
            for tool in category.tools() {
                let dev = std::ptr::eq(category, &CATEGORIES[DEVELOPMENT]);
                assert_eq!(what(tool.name).is_some(), !dev, "{}", tool.name);
            }
            // Every recommended app is in its list
            assert!(!category.recommended.is_empty(), "{}", category.title);
            for name in category.recommended {
                assert!(category.tools().any(|tool| tool.name == *name), "{name}");
            }
            // An app is in one list only
            for tool in category.tools() {
                assert!(apps.insert(tool.name), "{}", tool.name);
            }
        }
        // (and no words for an app that is in no list)
        for (name, _) in WHAT {
            assert!(apps.contains(name), "{name}: in no list");
        }
    }

    /// GeForce NOW is offered on every computer, with a warning where NVIDIA
    /// does not support it
    #[test]
    fn an_nvidia_card_adds_a_note_on_geforce_now() {
        assert!(
            CATEGORIES[GAMES]
                .tools()
                .any(|tool| tool.name == "GeForce NOW")
        );
        for (n, category) in CATEGORIES.iter().enumerate() {
            let without: Vec<_> = category_notes(n, false).collect();
            let with: Vec<_> = category_notes(n, true).collect();
            let own = usize::from(!category.note.is_empty());
            assert_eq!(without.len(), own, "{}", category.title);
            assert_eq!(with[..own], without[..], "{}", category.title);
            let more: &[&str] = if n == GAMES { &[GEFORCE_NOW_NOTE] } else { &[] };
            assert_eq!(&with[own..], more, "{}", category.title);
        }
    }

    /// A tile says what is chosen first, then what is already there (its
    /// names after the tick, the whole sentence for a screen reader), else
    /// a few of its apps. What comes with Sterenn OS is not counted
    #[test]
    fn tiles_say_what_is_there() {
        let games = &CATEGORIES[GAMES];
        let at = |name: &str| games.tools().position(|tool| tool.name == name).unwrap();
        let (steam, heroic) = (at("Steam"), at("Heroic"));
        let none = BTreeSet::new();
        assert_eq!(
            tile_caption(games, &none, &none),
            Says::Words(games.caption.to_owned())
        );
        let installed = BTreeSet::from([steam, heroic]);
        let there = tile_caption(games, &none, &installed);
        assert_eq!(there, Says::There("Steam, Heroic".to_owned()));
        assert_eq!(there.sentence(), "Installed: Steam, Heroic");
        // (ticked and still to install: chosen)
        let chosen = BTreeSet::from([steam]);
        assert_eq!(
            tile_caption(games, &chosen, &none),
            Says::Words("Chosen: Steam".to_owned())
        );
        // (ticked and installed: there)
        assert_eq!(
            tile_caption(games, &chosen, &chosen),
            Says::There("Steam".to_owned())
        );
        // Firefox alone is not something installed by the person
        let browsers = &CATEGORIES[BROWSERS];
        let firefox = BTreeSet::from([0]);
        assert!(matches!(
            tile_caption(browsers, &none, &firefox),
            Says::Words(_)
        ));
    }
}
