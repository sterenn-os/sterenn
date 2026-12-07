// The kinds of apps Sterenn OS offers to install without a terminal, the
// same in the first steps tour and in Sterenn OS Tools (Install apps): the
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
use cosmic::iced::core::text::Wrapping;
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
    /// Said under the list, when it has something to add (Tools says how
    /// the list works first)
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
        // (Thunderbird comes with Sterenn OS: ticked and grey, KEPT)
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
        // Firefox comes with Sterenn OS: ticked and grey (KEPT)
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
        caption: "GIMP, Inkscape, Krita, darktable…",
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
        caption: "GCompris, Stellarium, GeoGebra…",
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
        // As Bluefin's developer mode: Docker and Podman Desktop, with VS Code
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

/// Firefox's and Thunderbird's Flatpaks
pub const FIREFOX_APP: &str = "org.mozilla.firefox";
pub const THUNDERBIRD_APP: &str = "org.mozilla.thunderbird";
/// Not on Flathub: from NVIDIA's own repository (flatpaks.rs)
pub const GEFORCE_NOW_APP: &str = "com.nvidia.geforcenow";

/// Apps that come with Sterenn OS (first-boot apps) and stay: once
/// installed, their box stays ticked and grey in the lists of Tools too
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
/// opens the Web apps tool of Sterenn OS Tools
pub const WEB_APPS_AT: usize = 2;
pub const WEB_APPS_TITLE: &str = "Web apps";
pub const WEB_APPS_CAPTION: &str = "WhatsApp, Netflix, Gmail…";
pub const WEB_APPS_ICON: &str = "web-browser-symbolic";

/// Said under the developer tools while Homebrew is not there
pub const NO_BREW: &str =
    "Homebrew is not set up yet: only the apps from Flathub can be installed now.";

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
        WEB_APPS_TITLE,
        WEB_APPS_CAPTION,
    ];
    for category in CATEGORIES {
        texts.extend([category.title, category.caption, category.done]);
        texts.extend(Some(category.note).filter(|note| !note.is_empty()));
        texts.extend(category.groups.iter().map(|(heading, _)| *heading));
    }
    let mut seen = BTreeSet::new();
    texts.retain(|text| seen.insert(*text));
    texts
}

/// What a tile says under its title: the apps chosen, else the apps
/// installed (not counting those that come with Sterenn OS), else a few of
/// its apps
pub fn tile_caption(
    category: &Category,
    chosen: &BTreeSet<usize>,
    installed: &BTreeSet<usize>,
) -> String {
    let new: BTreeSet<usize> = chosen.difference(installed).copied().collect();
    let installed = without_kept(category, installed);
    if !new.is_empty() {
        fill(tr("Chosen: {}"), &category.names(&new))
    } else if !installed.is_empty() {
        fill(tr("Installed: {}"), &category.names(&installed))
    } else {
        tr(category.caption).to_owned()
    }
}

/// A category's tile: its symbol, title and caption, and an arrow, as one
/// button that opens its list
pub fn tile<'a, M: Clone + 'static>(
    category: &'static Category,
    caption: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    any_tile(category.icon, category.title, caption, false, on_press)
}

/// A category's tile while its apps are installed: a spinner in place of
/// the arrow, as on the toolbox's rows
pub fn working_tile<'a, M: Clone + 'static>(
    category: &'static Category,
    caption: String,
    on_press: Option<M>,
) -> Element<'a, M> {
    any_tile(category.icon, category.title, caption, true, on_press)
}

/// The web apps tile, in the place WEB_APPS_AT among the categories' tiles
pub fn with_web_apps<'a, M: Clone + 'static>(
    mut tiles: Vec<Element<'a, M>>,
    on_press: Option<M>,
) -> Vec<Element<'a, M>> {
    let tile = any_tile(
        WEB_APPS_ICON,
        WEB_APPS_TITLE,
        tr(WEB_APPS_CAPTION).to_owned(),
        false,
        on_press,
    );
    tiles.insert(WEB_APPS_AT.min(tiles.len()), tile);
    tiles
}

fn any_tile<'a, M: Clone + 'static>(
    icon: &'static str,
    title: &'static str,
    caption: String,
    working: bool,
    on_press: Option<M>,
) -> Element<'a, M> {
    let cosmic::cosmic_theme::Spacing {
        space_s, space_m, ..
    } = theme::spacing();
    let lines = widget::column::with_capacity(2)
        .spacing(2)
        .push(text::heading(tr(title)))
        .push(dim_caption(caption.clone()).wrapping(Wrapping::Word))
        .width(Length::Fill);
    widget::row::with_capacity(3)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(crate::style::symbol(icon, 24))
        .push(lines)
        .push(if working {
            Element::from(widget::progress_bar::indeterminate_circular().size(16.0))
        } else {
            crate::style::symbol("go-next-symbolic", 16).into()
        })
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

/// Tiles in two columns
pub fn grid<'a, M: 'static>(tiles: Vec<Element<'a, M>>) -> Element<'a, M> {
    let space_xs = theme::spacing().space_xs;
    let mut lines = widget::column::with_capacity(tiles.len().div_ceil(2)).spacing(space_xs);
    let mut tiles = tiles.into_iter().peekable();
    while tiles.peek().is_some() {
        let mut line = widget::row::with_capacity(2).spacing(space_xs);
        let mut count = 0;
        for tile in tiles.by_ref().take(2) {
            line = line.push(tile);
            count += 1;
        }
        if count == 1 {
            line = line.push(widget::space::horizontal().width(Length::Fill));
        }
        lines = lines.push(line);
    }
    lines.width(Length::Fill).into()
}

/// A category's apps by group, each with its checkbox: the group's name on
/// the left, its apps in three columns on the right. `can_tick` says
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
            let label = widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::End)
                .push(name)
                .push_maybe(star.then(|| {
                    crate::style::symbol(STAR, 12)
                        .apply(widget::container)
                        .padding([0, 0, 4, 0])
                }));
            // 32 px high at least, as every button (two lines when a long
            // name wraps)
            let cell = widget::row::with_capacity(2)
                .align_y(Alignment::Center)
                .push(widget::space::vertical().height(32).width(0))
                .push(
                    widget::row::with_capacity(2)
                        .spacing(space_xxs)
                        .align_y(Alignment::Center)
                        .push(checkbox)
                        .push(label),
                );
            let name = if star {
                format!("{}, {}", tool.name, tr("Recommended"))
            } else {
                tool.name.to_owned()
            };
            cells.push(
                crate::style::switch_row(cell, name, enabled.then(|| on_tick(i, !on)))
                    .apply(widget::container)
                    .width(Length::Fixed(140.0))
                    .into(),
            );
        }
        let mut lines = widget::column::with_capacity(cells.len().div_ceil(3))
            .spacing(space_xxs)
            .width(Length::Fill);
        let mut cells = cells.into_iter().peekable();
        while cells.peek().is_some() {
            let mut line = widget::row::with_capacity(3).spacing(space_s);
            for cell in cells.by_ref().take(3) {
                line = line.push(cell);
            }
            lines = lines.push(line);
        }
        rows.push(
            widget::row::with_capacity(2)
                .spacing(space_s)
                .push(
                    text::heading(tr(heading))
                        .wrapping(Wrapping::Word)
                        .width(Length::Fixed(150.0)),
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
        .push(text::caption(text).wrapping(Wrapping::Word))
        .width(Length::Fill)
        .into()
}

/// Whether an app can be installed now: Homebrew's need Homebrew
pub fn available(tool: &DevTool) -> bool {
    matches!(tool.kind, ToolKind::Flatpak(_)) || std::path::Path::new(devtools::BREW).exists()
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
    }
}
