// The menu's tests: its entries, and the rows' titles and captions beside
// their buttons, fit in every language. Each tool's way up

use super::*;
use crate::text_width::{in_catalog, width};

/// English, then the Tools catalogs (po/tools)
fn catalogs() -> Vec<(String, Vec<(String, String)>)> {
    crate::text_width::catalogs("po/tools")
}

/// The room of a row's texts: the page, less the list's padding and the
/// row's on each side, its 32 px symbol, the chevron and the 12 px between
/// the four (the buttons' own width comes off it)
const ROW_TEXT: f32 = PAGE_WIDTH - 2.0 * LIST_PADDING as f32 - 2.0 * 8.0 - 32.0 - 16.0 - 3.0 * 12.0;

/// What a row's buttons take: a button its label (14 px text) and 16 px
/// on each side, the padlock of common::admin_only, the battery's switch,
/// and 4 px between them
fn controls(catalog: &[(String, String)], labels: &[&str]) -> f32 {
    let each: f32 = labels
        .iter()
        .map(|label| match *label {
            "padlock" => 16.0,
            "switch" => 48.0,
            label => width(in_catalog(catalog, label), 14.0) + 32.0,
        })
        .sum();
    each + 4.0 * labels.len().saturating_sub(1) as f32
}

/// The buttons a tool's row can show at most at once ("Later" on a
/// warning, the padlock for a standard account)
fn widest(tool: Tool) -> &'static [&'static [&'static str]] {
    match tool {
        Tool::Update => &[
            &["Check now", "Later"],
            &["Open", "Later"],
            &["Download"],
            &["Restart"],
        ],
        Tool::Backup => &[&["padlock", "Set up", "Later"]],
        Tool::Space => &[&["padlock", "Clean up", "Later"]],
        Tool::Print => &[&["Add or set up"]],
        Tool::Tablet => &[&["padlock", "Install", "Later"], &["Open"]],
        Tool::Battery => &[&["switch"]],
        Tool::Help => &[&["Open the guide"]],
        Tool::Disks | Tool::Nvidia | Tool::Repair => &[&["Later"]],
        _ => &[&[]],
    }
}

/// Every tool's name fits on its row's one line beside the most buttons
/// it can have, in every language (14 px, semibold: a little wider than
/// the table's regular letters)
#[test]
fn row_titles_fit() {
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for tool in rows() {
            let name = in_catalog(catalog, tool.title());
            for labels in widest(tool) {
                let room = ROW_TEXT - controls(catalog, labels);
                let px = width(name, 14.0) * 1.05;
                if px > room {
                    too_long.push(format!("{lang}: {name} ({px:.0} px of {room:.0})"));
                }
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "tool names cut:\n{}",
        too_long.join("\n")
    );
}

/// What a row can say: the text, a long example of its value, the buttons
/// shown with it. A new caption goes in this list.
const CAPTIONS: &[(&str, &str, &[&str])] = &[
    ("Up to date", "", &["Check now"]),
    ("Up to date, version {}", "F45.20261128.1", &["Check now"]),
    ("Ready at the next restart.", "", &["Restart"]),
    ("A new version is available", "", &["Download"]),
    ("Updates are paused", "", &["Later"]),
    ("No more security fixes", "", &["Check now", "Later"]),
    ("Updates are not going through", "", &["Check now", "Later"]),
    ("A version did not start", "", &["Check now", "Later"]),
    ("Automatic updates are off", "", &["Check now", "Later"]),
    ("One device has an update.", "", &["Open", "Later"]),
    ("{} devices have an update.", "12", &["Open", "Later"]),
    ("Not checked yet", "", &["Check now"]),
    ("Not checked for {} days", "99", &["Check now"]),
    ("The version could not be read.", "", &["Later"]),
    ("Checking…", "", &[]),
    ("Not set up yet.", "", &["padlock", "Set up", "Later"]),
    ("Last backup today.", "", &[]),
    ("Last backup yesterday.", "", &[]),
    ("Last backup {} days ago.", "99", &["Later"]),
    ("Backing up…", "", &[]),
    ("No copy yet.", "", &["Later"]),
    ("The backup drive is full.", "", &["Later"]),
    ("The backup drive is almost full.", "", &["Later"]),
    ("The backup copies are damaged.", "", &["Later"]),
    ("Files are missing from the last copy.", "", &["Later"]),
    ("The drive holds no copies of this backup.", "", &["Later"]),
    ("The last copies did not go through.", "", &["Later"]),
    ("The backup’s settings could not be read.", "", &["Later"]),
    ("{} requests from your children", "12", &["Answer", "Later"]),
    (
        "Almost full: {} free.",
        "999.9 MB",
        &["padlock", "Clean up", "Later"],
    ),
    ("{} free", "999.9 GB", &["padlock", "Clean up"]),
    ("Cleaning up…", "", &[]),
    ("No printer added yet.", "", &["Add or set up"]),
    (
        "Not recognized: a driver may help.",
        "",
        &["padlock", "Install", "Later"],
    ),
    ("No tablet plugged in", "", &["Open"]),
    ("Charging stops at 80%.", "", &["switch"]),
    ("Off: charges to 100%.", "", &["switch"]),
    ("None opens at startup yet.", "", &[]),
    ("Its driver waits for your OK.", "", &["Later"]),
    ("NVIDIA’s own driver is available", "", &[]),
    ("Downloading the NVIDIA edition…", "", &[]),
    ("NVIDIA’s driver starts at the next restart", "", &[]),
    ("The open driver is in use.", "", &[]),
    ("Back to the version of {}", "28 de fevereiro", &[]),
    ("The guided tour of the first start.", "", &[]),
    ("1 app removed. Put it back?", "", &["Later"]),
    ("{} apps removed. Put them back?", "12", &["Later"]),
];

/// Every caption a row can show fits on its one line beside the buttons
/// shown with it, in every language (caption size)
#[test]
fn row_captions_fit() {
    let mut captions = CAPTIONS.to_vec();
    // (the computer's name, at the top of Your computer)
    captions.push((
        "This computer’s name on the network and in Bluetooth.",
        "",
        &["Rename…"],
    ));
    for (_, _, caption, _) in SETTINGS_PAGES {
        captions.push((caption, "", &[]));
    }
    // (every tool's usual caption, with its usual button)
    for tool in rows() {
        let labels: &[&str] = match tool {
            Tool::Update => &["Check now"],
            Tool::Backup => &["padlock", "Set up"],
            Tool::Space => &["padlock", "Clean up"],
            Tool::Print => &["Add or set up"],
            Tool::Help => &["Open the guide"],
            _ => &[],
        };
        captions.push((tool.texts().2, "", labels));
    }
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for (text, value, labels) in &captions {
            let shown = fill(in_catalog(catalog, text), value);
            let room = ROW_TEXT - controls(catalog, labels);
            let px = width(&shown, sterenn_apps::style::CAPTION);
            if px > room {
                too_long.push(format!("{lang}: {shown} ({px:.0} px of {room:.0})"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "row captions cut:\n{}",
        too_long.join("\n")
    );
}

/// The longest name the computer can be given (30 characters, all wide
/// capitals) fits on its one line at the top of Your computer, beside
/// Rename…, in every language (the block has no chevron: 28 px more).
/// Only 30 W, wider still, lose their last letter to "…" in Spanish.
#[test]
fn the_computers_name_fits() {
    let name = "M".repeat(30);
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        let room = ROW_TEXT + 16.0 + 12.0 - controls(catalog, &["Rename…"]);
        let px = width(&name, 14.0) * 1.05;
        if px > room {
            too_long.push(format!("{lang}: {px:.0} px of {room:.0}"));
        }
    }
    assert!(too_long.is_empty(), "name cut:\n{}", too_long.join("\n"));
}

/// The menu's entries fit in its width (280 px at most, less its padding,
/// the symbol and the space after it) in every language, and so do the
/// themes' titles at the top of their pages
#[test]
fn menu_entries_fit() {
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        let titles = SECTIONS.map(Section::title);
        for title in titles.iter().chain(&["Settings"]) {
            let name = in_catalog(catalog, title);
            let px = width(name, 14.0);
            if px > 230.0 {
                too_long.push(format!("{lang}: {name} ({px:.0} px)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "menu entries cut:\n{}",
        too_long.join("\n")
    );
}

/// Up from a tool: to its theme's page, Web apps and Microsoft fonts to
/// Install apps, Your picture to Make it yours. Nowhere from a tool the
/// menu opens itself, to the tiles when they replace the menu
#[test]
fn every_tool_has_its_way_up() {
    for tool in Tool::ALL {
        let (up, under_tiles) = (up_to(tool, false), up_to(tool, true));
        match tool {
            Tool::Apps | Tool::Look | Tool::Advanced => {
                assert!(up.is_none(), "{tool:?}");
                assert!(
                    matches!(under_tiles, Some(Message::Section(Section::Essentials))),
                    "{tool:?}"
                );
            }
            Tool::WebApps | Tool::Fonts => {
                assert!(
                    matches!(up, Some(Message::Open(Some(Tool::Apps)))),
                    "{tool:?}"
                )
            }
            Tool::Picture => {
                assert!(
                    matches!(up, Some(Message::Open(Some(Tool::Look)))),
                    "{tool:?}"
                )
            }
            _ => assert!(
                matches!(up, Some(Message::Section(section)) if section == Section::of(tool)
                    && section.page().is_none()),
                "{tool:?}"
            ),
        }
    }
}

/// How many lines a text takes in `room`, cut between its words
fn lines(text: &str, room: f32) -> usize {
    let size = sterenn_apps::style::CAPTION;
    let mut lines = vec![String::new()];
    for word in text.split(' ') {
        let line = lines.last_mut().expect("a line");
        let longer = format!("{line} {word}");
        if line.is_empty() {
            *line = word.to_owned();
        } else if width(&longer, size) > room {
            lines.push(word.to_owned());
        } else {
            *line = longer;
        }
    }
    lines.len()
}

/// The tiles in place of the menu, at their narrowest: each name on its one
/// line, and whatever is said under it on two, in every language
#[test]
fn large_tiles_fit() {
    let room = tools_tiles::TILE - 2.0 * f32::from(tools_tiles::PADDING[1]);
    let titles = (Section::Essentials.tools().iter())
        .map(|tool| tool.title())
        .chain(SECTIONS.map(Section::title))
        .chain(["Settings"])
        .chain(tools_tiles::GROUPS.map(|(title, _)| title));
    let captions = (CAPTIONS.iter().map(|(text, value, _)| (*text, *value)))
        .chain(SECTIONS.map(|section| (section.caption(), "")))
        .chain((Section::Essentials.tools().iter()).map(|tool| (tool.texts().2, "")))
        // (what a theme's tile says of its page: tools_status.rs)
        .chain([
            (tools_tiles::SETTINGS_CAPTION, ""),
            (LIVE_COMPUTER, ""),
            (LIVE_LOOK, ""),
            ("{} things need your attention.", "12"),
            ("NVIDIA’s driver waits for your OK", ""),
            ("A disk did not open at startup", ""),
            ("A drawing tablet is not recognized", ""),
            ("An app that comes with Sterenn OS was removed", ""),
            ("{} apps that come with Sterenn OS were removed", "12"),
        ]);
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for title in titles.clone() {
            let name = in_catalog(catalog, title);
            let px = width(name, 14.0) * 1.05;
            if px > room {
                too_long.push(format!("{lang}: {name} ({px:.0} px of {room:.0})"));
            }
        }
        for (text, value) in captions.clone() {
            let shown = fill(in_catalog(catalog, text), value);
            let lines = lines(shown.trim_end_matches('.'), room);
            if lines > 2 {
                too_long.push(format!("{lang}: {shown} ({lines} lines)"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "tiles too small:\n{}",
        too_long.join("\n")
    );
}

/// Install apps' tiles: what each says under its title before anything is
/// installed fits on its one line in every language (caption size), so that the
/// ellipsis only cuts a long list of apps (apps::any_tile: two tiles a line,
/// each its padding, its 24 px symbol, its 16 px arrow and the spaces
/// before them)
#[test]
fn tile_captions_fit() {
    let cosmic::cosmic_theme::Spacing {
        space_xs,
        space_s,
        space_m,
        ..
    } = cosmic::theme::spacing();
    let tile = (PAGE_WIDTH - f32::from(space_xs)) / 2.0;
    let room =
        tile - 2.0 * f32::from(space_m) - 24.0 - 16.0 - f32::from(space_s) - f32::from(space_xs);
    let captions = crate::apps::CATEGORIES
        .iter()
        .map(|category| category.caption)
        .chain([crate::apps::WEB_APPS_CAPTION]);
    let mut too_long = Vec::new();
    for (lang, catalog) in &catalogs() {
        for caption in captions.clone() {
            let text = in_catalog(catalog, caption);
            let px = width(text, sterenn_apps::style::CAPTION);
            if px > room {
                too_long.push(format!("{lang}: {text} ({px:.0} px of {room:.0})"));
            }
        }
    }
    assert!(
        too_long.is_empty(),
        "tile captions cut:\n{}",
        too_long.join("\n")
    );
}
