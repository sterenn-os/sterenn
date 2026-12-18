// The first steps tour's content: where the person comes from, what each
// page says and offers (rows, buttons, lists), for the tour, the live ISO's
// welcome tour and the small dialogs (main.rs runs them, tour_view.rs
// draws them), and every text of them for the translation check.

use super::*;

/// Where the person comes from (first page of the first steps tour), kept
/// in ~/.config/sterenn/tour-origin for the next time
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Origin {
    Windows,
    Mac,
    Linux,
    /// A tablet or a phone, or a first computer: compared with the phone
    Phone,
}

impl Origin {
    pub(super) const ALL: [Origin; 4] =
        [Origin::Windows, Origin::Mac, Origin::Linux, Origin::Phone];

    pub(super) fn key(self) -> &'static str {
        match self {
            Origin::Windows => "windows",
            Origin::Mac => "macos",
            Origin::Linux => "linux",
            Origin::Phone => "phone",
        }
    }

    pub(super) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|origin| origin.key() == key)
    }

    /// Icon, name and what the tour does for them
    pub(super) fn card(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Origin::Windows => ("computer-symbolic", "Windows", "Your bearings from Windows"),
            Origin::Mac => (
                "computer-laptop-symbolic",
                "macOS",
                "Your bearings from the Mac",
            ),
            Origin::Linux => (
                "utilities-terminal-symbolic",
                "Linux",
                "What is different here",
            ),
            Origin::Phone => (
                "smartphone-symbolic",
                "Tablet, phone",
                "Or a first computer",
            ),
        }
    }
}

/// tour-level's value for the short tour
pub(super) const EXPERIENCED: &str = "experienced";

/// Things to try on the "Try it" page: each button does the real thing
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Try {
    Launcher,
    AppLibrary,
    Workspaces,
    Tiling,
    Screenshot,
}

impl Try {
    pub(super) const ALL: [Try; 5] = [
        Try::Launcher,
        Try::AppLibrary,
        Try::Workspaces,
        Try::Tiling,
        Try::Screenshot,
    ];

    /// The "Try it" page's rows: the launcher and the app library are on
    /// the desktop page, just before
    pub(super) const ON_PAGE: [Try; 3] = [Try::Workspaces, Try::Tiling, Try::Screenshot];

    pub(super) fn texts(self) -> (&'static str, &'static str) {
        match self {
            Try::Launcher => (
                "Open the launcher",
                "Press Super, type the name of an app, then Enter.",
            ),
            Try::AppLibrary => ("See all your apps", "Super + A"),
            Try::Workspaces => (
                "See your workspaces",
                "Super + W: one desktop per activity. Super + Ctrl + arrows goes from one to the next.",
            ),
            Try::Tiling => (
                "Tile your windows",
                "Windows side by side, without overlap. Super + Y turns it on or off.",
            ),
            Try::Screenshot => (
                "Take a screenshot",
                "Super + Shift + S, or the Print Screen key",
            ),
        }
    }

    /// The symbol in front of its row
    pub(super) fn symbol(self) -> &'static str {
        match self {
            Try::Launcher => "system-search-symbolic",
            Try::AppLibrary => "view-app-grid-symbolic",
            Try::Workspaces => "preferences-workspaces-symbolic",
            Try::Tiling => "preferences-window-management-symbolic",
            Try::Screenshot => "camera-photo-symbolic",
        }
    }

    /// The COSMIC program behind the shortcut (cosmic-settings-daemon's
    /// system actions)
    pub(super) fn program(self) -> Option<&'static str> {
        match self {
            Try::Launcher => Some("cosmic-launcher"),
            Try::AppLibrary => Some("cosmic-app-library"),
            Try::Workspaces => Some("cosmic-workspaces"),
            Try::Screenshot => Some("cosmic-screenshot"),
            Try::Tiling => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) enum Action {
    /// A program and its arguments
    Launch(&'static [&'static str]),
    OpenUri(String),
    Install,
    /// A "Try it" button in a row: does the real thing (Message::Try)
    Try(Try),
    /// A child's explorer's missions, which the tour gives way to
    Missions,
}

/// A row: title, caption and maybe a button
pub(super) struct Row {
    pub(super) title: &'static str,
    pub(super) caption: &'static str,
    pub(super) button: Option<(&'static str, Action)>,
}

/// A row whose button turns tiling on or off (Try::Tiling; the view says
/// "Turn off" once it is on)
pub(super) fn tiling_row(title: &'static str, caption: &'static str) -> Row {
    row_button(title, caption, "Turn on", Action::Try(Try::Tiling))
}

/// What tiling does, under the "→ tiling" rows of the bearings
const TILING: &str =
    "Super + Y puts your windows side by side, without overlap. Off to start with.";

pub(super) const fn row(title: &'static str, caption: &'static str) -> Row {
    Row {
        title,
        caption,
        button: None,
    }
}

pub(super) fn row_button(
    title: &'static str,
    caption: &'static str,
    label: &'static str,
    action: Action,
) -> Row {
    Row {
        title,
        caption,
        button: Some((label, action)),
    }
}

/// A card of the live tour's "What you get" page: a color icon of the
/// Sterenn OS icon theme, a title and a caption (key combinations show as
/// keys)
pub(super) struct Highlight {
    pub(super) icon: &'static str,
    pub(super) title: &'static str,
    pub(super) caption: &'static str,
}

const fn highlight(icon: &'static str, title: &'static str, caption: &'static str) -> Highlight {
    Highlight {
        icon,
        title,
        caption,
    }
}

/// What Sterenn OS offers, two by two: the family first, then the apps,
/// the everyday comfort and those who know Linux
pub(super) const HIGHLIGHTS: &[Highlight] = &[
    highlight(
        "sterenn-update",
        "Automatic updates",
        "Applied at the next restart. Going back takes one click.",
    ),
    highlight(
        "sterenn-parental-controls",
        "Parental controls",
        "Screen time, bedtime, a family web filter and the apps you allow.",
    ),
    highlight(
        "sterenn-welcome",
        "A guided tour",
        "Theme, everyday apps and your bearings from Windows or Mac.",
    ),
    highlight(
        "sterenn-tools",
        "Control Center",
        "Backups, printers, changing computers… all without a terminal.",
    ),
    highlight(
        "com.system76.CosmicStore",
        "Thousands of apps",
        "Firefox, Thunderbird and more are installed. COSMIC Store has the rest.",
    ),
    highlight(
        "webapp-manager",
        "Web apps",
        "WhatsApp, Netflix, Gmail… in their own window, like an app.",
    ),
    highlight(
        "org.mozilla.firefox",
        "Firefox protects your privacy",
        "Ad blocker built in, no telemetry, secure connections.",
    ),
    highlight(
        "steam",
        "Games",
        "Steam and Heroic in one click. Most Windows games run through Proton.",
    ),
    highlight(
        "cs-tiling",
        "Tiled windows",
        "Super + Y puts them side by side.",
    ),
    highlight(
        "org.gnome.Terminal",
        "For Linux users",
        "Fedora Atomic and COSMIC. Homebrew, Distrobox and ujust.",
    ),
];

/// What a page shows under its description
pub(super) enum Body {
    /// The welcome illustration (HERO, or the logo when it is missing),
    /// with the accessibility row under it (live tour)
    Welcome,
    /// Where the person comes from, the accessibility row and the progress
    /// of the first-boot apps (first steps tour)
    Origin,
    /// Theme, wallpaper, avatar, dock: applied at once
    Look,
    /// The desktop drawn small, and where the apps, the search and Sterenn
    /// OS Tools are (tour_desktop.rs)
    Desktop,
    /// The kinds of apps, as tiles that open a list to tick (apps.rs)
    Profiles,
    /// The experienced tour's page: what is different here (rows), then
    /// the password managers and developer tools tiles
    Essentials(Vec<Row>),
    /// Buttons that do the real thing
    Try,
    /// What was done, what the computer needs, backups and help
    Ready,
    /// What Sterenn OS offers, as cards with a color icon (live tour)
    Highlights(&'static [Highlight]),
    /// Title and subtitle rows, some with a button
    Rows(Vec<Row>),
    /// Live session: what this computer has, checked (readiness.rs)
    Readiness,
    /// Live session's last page: the checks to look at before installing,
    /// and the install guide
    Install,
    /// A child's tour (tour_child.rs): its picture and its wallpaper
    ChildLook,
    /// ... the rules its parents turned on
    ChildRules,
    /// ... and the apps it can use
    ChildApps,
}

pub(super) struct Page {
    pub(super) title: &'static str,
    pub(super) description: Option<&'static str>,
    pub(super) body: Body,
    /// Button under the rows
    pub(super) button_after: Option<(&'static str, Action)>,
    /// Short dimmed line at the bottom
    pub(super) note: Option<&'static str>,
}

impl Page {
    pub(super) fn new(title: &'static str, description: Option<&'static str>, body: Body) -> Self {
        Self {
            title,
            description,
            body,
            button_after: None,
            note: None,
        }
    }
}

/// The Sterenn OS site in the session language
pub(super) fn docs_url() -> String {
    format!("{SITE}{}docs/", crate::i18n::site_folder())
}

/// The install guide, at one of its steps ("disk") or at the top ("")
pub(super) fn install_url(step: &str) -> String {
    let anchor = if step.is_empty() {
        String::new()
    } else {
        format!("#{step}")
    };
    format!("{SITE}{}install/{anchor}", crate::i18n::site_folder())
}

pub(super) const DISTROSHELF: &[&str] = &["flatpak", "run", "com.ranfdev.DistroShelf"];
pub(super) const FLATSEAL: &[&str] = &["flatpak", "run", "com.github.tchx84.Flatseal"];
pub(super) const FIREFOX: &[&str] = &["flatpak", "run", "org.mozilla.firefox"];
/// The web apps tile of the apps page: Control Center on Web apps
pub(super) const WEB_APPS: &[&str] = &[TOOLS, "--tool", "web-apps"];
/// The parents' row of the last page
pub(super) const PARENTAL: &str = "/usr/libexec/sterenn-parental-controls";
pub(super) const THUNDERBIRD: &[&str] = &["flatpak", "run", "org.mozilla.thunderbird"];
pub(super) const FIRMWARE: &[&str] = &["flatpak", "run", "org.gnome.Firmware"];

/// What is different on Sterenn OS for someone who knows Linux: the
/// Linux bearings, and the first rows of the experienced tour
pub(super) fn linux_rows() -> Vec<Row> {
    vec![
        row_button(
            "The system is an image",
            "Signed and read-only, it updates as a whole: no dnf on the system, and the previous version is one click away.",
            "Updates",
            Action::Launch(&[UPDATES_APP]),
        ),
        row_button(
            "Apps → COSMIC Store",
            "Flatpak apps from Flathub, kept apart from the system",
            "Open COSMIC Store",
            Action::Launch(&["cosmic-store"]),
        ),
        row_button(
            "Packages from other distributions → DistroShelf",
            "Arch, Debian, Ubuntu… in a container that shares your home folder, set up in a few clicks",
            "Open DistroShelf",
            Action::Launch(DISTROSHELF),
        ),
        row_button(
            "If you like the terminal",
            "ujust lists the system’s recipes, brew installs command line tools: the guide has them all.",
            "Sterenn OS guide",
            Action::OpenUri(docs_url()),
        ),
    ]
}

/// Where everything is, for someone new: each row has its "Try" button
/// when there is something to try. Nobody said where they come from: the
/// "Try it" page
pub(super) fn bearings(origin: Option<Origin>) -> Page {
    let rows = match origin {
        Some(Origin::Linux) => {
            let mut rows = linux_rows();
            rows.insert(
                1,
                tiling_row(
                    "Automatic tiling",
                    "Like i3 or Hyprland, with nothing to install: Super + Y. Off to start with.",
                ),
            );
            rows
        }
        Some(Origin::Mac) => vec![
            row(
                "Command key → Ctrl, most of the time",
                "Copy, paste, save: Ctrl + C, Ctrl + V, Ctrl + S",
            ),
            row_button(
                "Spotlight → the Super key",
                "Super opens the launcher: type the name of an app",
                "Try",
                Action::Try(Try::Launcher),
            ),
            row_button(
                "App Store → COSMIC Store",
                "Apps install and update from there",
                "Open",
                Action::Launch(&["cosmic-store"]),
            ),
            row_button(
                "Finder → Files",
                "Super + E opens it",
                "Try",
                Action::Launch(&["cosmic-files"]),
            ),
            row_button(
                "Mission Control → Super + W",
                "Your windows and workspaces at a glance",
                "Try",
                Action::Try(Try::Workspaces),
            ),
            tiling_row("Split View → tiling", TILING),
        ],
        Some(Origin::Windows) => vec![
            row_button(
                "Windows key → the Super key",
                "It opens the launcher, like the Start menu: type the name of an app",
                "Try",
                Action::Try(Try::Launcher),
            ),
            row_button(
                "Task View → Super + W",
                "Your windows and workspaces at a glance",
                "Try",
                Action::Try(Try::Workspaces),
            ),
            row_button(
                "Microsoft Store → COSMIC Store",
                "Apps install and update from there",
                "Open",
                Action::Launch(&["cosmic-store"]),
            ),
            row_button(
                "File Explorer → Files",
                "Super + E opens it, as on Windows",
                "Try",
                Action::Launch(&["cosmic-files"]),
            ),
            // (LibreOffice: on the apps page, with Word and Excel files)
            tiling_row("Snap → tiling", TILING),
            // A reminder: nothing to try
            row(
                "Same as on Windows",
                "Alt + Tab, Ctrl + C and Ctrl + V, Super + Shift + S for a screenshot, Ctrl + Shift + Esc for the task manager",
            ),
        ],
        // (also for a first computer: the phone is what most people know)
        Some(Origin::Phone) => vec![
            row_button(
                "App drawer → All your apps",
                "The grid of all your apps: Super + A",
                "Try",
                Action::Try(Try::AppLibrary),
            ),
            row_button(
                "Play Store, App Store → COSMIC Store",
                "Apps install and update from there",
                "Open",
                Action::Launch(&["cosmic-store"]),
            ),
            row_button(
                "Recent apps → Super + W",
                "Your open windows at a glance, to go from one to another",
                "Try",
                Action::Try(Try::Workspaces),
            ),
            row_button(
                "Gallery and files → Files",
                "Photos, documents and downloads, sorted in folders: Super + E",
                "Try",
                Action::Launch(&["cosmic-files"]),
            ),
            row_button(
                "Screenshot → Super + Shift + S",
                "Or the Print Screen key: the whole screen, a window or an area",
                "Try",
                Action::Try(Try::Screenshot),
            ),
            row(
                "Closing an app → the cross of its window",
                "At the top right. On a computer, an app stays open until you close it.",
            ),
        ],
        None => {
            return Page {
                note: Some(SHORTCUTS_NOTE),
                ..Page::new(
                    "Try it, it is safe",
                    Some("Each button does the real thing."),
                    Body::Try,
                )
            };
        }
    };
    Page {
        note: Some(SHORTCUTS_NOTE),
        ..Page::new(
            match origin {
                Some(Origin::Mac) => "Your bearings from the Mac",
                Some(Origin::Windows) => "Your bearings from Windows",
                Some(Origin::Phone) => "Your bearings from the phone",
                _ => "What is different here",
            },
            Some(match origin {
                Some(Origin::Linux) => {
                    "Another Linux, with its own habits, and an app for each of them."
                }
                _ => "What changes, and what stays the same. Try it, it is safe.",
            }),
            Body::Rows(rows),
        )
    }
}

/// sterenn-first-steps-autostart opens the tour at a login when this file
/// is in ~/.config/sterenn (--first-login), and the tour takes it away
pub(super) const PENDING: &str = "first-steps-pending";
/// Later was pressed once: the tour came back, and comes back no more
pub(super) const LATER_USED: &str = "first-steps-later";

/// Under the first page: what Later does (Message::Later)
const LATER_ONCE: &str = "“Later” closes the tour: it comes back once, at your next login.";
const LATER_STAYS: &str = "“Later” closes the tour: it stays in your apps as “First steps”.";

/// Under the bearings: where the other shortcuts are
pub(super) const SHORTCUTS_NOTE: &str = "Every shortcut: Super + F1.";

/// The page of the experienced Linux user's tour: what is different here,
/// then the developer tools and the password managers (Body::Essentials
/// adds them)
pub(super) fn essentials() -> Page {
    Page {
        // (the apps: the COSMIC Store row)
        note: Some("Automatic tiling: Super + Y. Every shortcut: Super + F1."),
        ..Page::new(
            "The essentials",
            Some("What is different here, and your tools."),
            Body::Essentials(linux_rows()),
        )
    }
}

/// The rows of the "Bring your things" window, made once
pub(super) static BELONGINGS: std::sync::LazyLock<Vec<Row>> =
    std::sync::LazyLock::new(belongings_rows);

/// "Bring your things" (--belongings, from the last page of the tour)
pub(super) fn belongings_rows() -> Vec<Row> {
    vec![
        row_button(
            "Files from an old disk",
            "Plug it in: it shows up in Files, on the left. A Windows partition of this computer too.",
            "Open Files",
            Action::Launch(&["cosmic-files"]),
        ),
        row_button(
            "Photos from a phone",
            "Android or iPhone, with or without a cable: Control Center shows you how.",
            "Get the photos",
            Action::Launch(&[TOOLS, "--tool", "phone"]),
        ),
        row_button(
            "From another Sterenn OS computer",
            "Your settings and the list of your apps, with the file saved there in Control Center → Change computers.",
            "Restore…",
            Action::Launch(&[TOOLS, "--restore"]),
        ),
        row_button(
            "Bookmarks and passwords",
            "Export them from your old browser (an HTML file for bookmarks, a CSV file for passwords), then import them in Firefox.",
            "Open Firefox",
            Action::Launch(FIREFOX),
        ),
        row_button(
            "Email",
            "Thunderbird sets up your account with just your address and password.",
            "Open Thunderbird",
            Action::Launch(THUNDERBIRD),
        ),
        row_button(
            "An app cannot see a folder or a USB drive?",
            "Apps run apart from the system and only see what they need. Flatseal gives them access to more.",
            "Open Flatseal",
            Action::Launch(FLATSEAL),
        ),
    ]
}

/// The pages of a tour. The first steps adapt to the person: the first page
/// asks where they come from (Windows, macOS, Linux, or a tablet or a phone,
/// for the bearings page), and those coming from Linux how well they know it: five short
/// pages, or three for the experienced. A child (an account with parental
/// controls rules) is asked nothing and gets its own first steps
pub(super) fn pages(
    mode: &Mode,
    origin: Option<Origin>,
    experienced: bool,
    child: Option<&Child>,
) -> Vec<Page> {
    match mode {
        Mode::FirstSteps => {
            if let Some(child) = child {
                return tour_child::pages(child);
            }
            let welcome = Page {
                note: Some(if system::tour_read(LATER_USED).is_some() {
                    LATER_STAYS
                } else {
                    LATER_ONCE
                }),
                ..Page::new(
                    "Welcome to Sterenn OS",
                    Some(
                        "Your system is installed and ready. Where do you come from? The tour adapts to you.",
                    ),
                    Body::Origin,
                )
            };
            let ready = Page::new(
                "You are ready",
                Some("What is done, and what is left for when you want."),
                Body::Ready,
            );
            // The short tour, for those who know Linux well (the choice
            // shows under the Linux card)
            if experienced && origin == Some(Origin::Linux) {
                return vec![welcome, essentials(), ready];
            }
            // No description: the wallpapers and pictures need
            // the room (each choice applies at once, which says it all)
            let look = Page::new("Make it yours", None, Body::Look);
            // Right after the layout is chosen, so that it shows as chosen
            let desktop = Page::new(
                tour_desktop::TITLE,
                Some(tour_desktop::DESCRIPTION),
                Body::Desktop,
            );
            let apps = Page {
                note: Some("Thousands of other apps are in COSMIC Store."),
                ..Page::new(
                    "Your apps",
                    Some(
                        "Open what concerns you and tick the apps you want, all free. Nothing installs without your OK.",
                    ),
                    Body::Profiles,
                )
            };
            vec![welcome, look, desktop, apps, bearings(origin), ready]
        }
        Mode::Live => vec![
            Page::new(
                "Welcome to Sterenn OS",
                Some(
                    "A desktop for the whole family that stays out of your way and keeps itself up to date.",
                ),
                Body::Welcome,
            ),
            Page::new(
                "Is this computer ready?",
                Some(
                    "Sterenn OS runs from the USB drive, without touching your disk. Here is what it found.",
                ),
                Body::Readiness,
            ),
            Page::new("What you get", None, Body::Highlights(HIGHLIGHTS)),
            Page::new(
                "Ready to install?",
                Some(
                    "The installer copies Sterenn OS to your disk. After that, it updates itself in the background.",
                ),
                Body::Install,
            ),
        ],
        Mode::Open(_) | Mode::Shortcuts | Mode::Belongings => Vec::new(),
    }
}

/// Texts that are not in a page (buttons, states, the other windows)
pub(super) const TEXTS: &[&str] = &[
    "Back",
    "Next",
    "Close",
    "Later",
    LATER_ONCE,
    LATER_STAYS,
    "Step {} of {}",
    "First steps",
    "Open",
    "Get started",
    "Install Sterenn OS",
    "Keep trying",
    "Accessibility",
    ACCESSIBILITY,
    "Settings",
    // First page
    "Linux and you",
    "I am new to it",
    "I know it well",
    "I know it well: a shorter tour, in three steps.",
    "Installing your apps: {} of {}",
    // Look
    "Theme",
    "Dark",
    "Light",
    "Wallpaper",
    "Your picture",
    "Layout",
    "Panel and dock: like the Mac. One bar at the bottom: like Windows.",
    "Panel and dock",
    "Bar at the bottom",
    "{}, current choice",
    // Your apps (the categories: apps.rs)
    "Install and continue",
    "Installing: {} of {}",
    "Ticked and gray: already installed.",
    "Homebrew is still being set up: the code editors and terminal tools can be chosen in a few minutes.",
    // What the computer needs (last page)
    "No internet connection",
    "Apps and updates need it.",
    "Network settings",
    "NVIDIA graphics card",
    "The NVIDIA edition has its driver: about 4 GB to download, active from the next restart.",
    "Switch",
    "Downloading the NVIDIA edition… This can take a while.",
    "The NVIDIA edition starts at the next restart.",
    "At the restart, a blue screen asks to enroll a key: choose Enroll MOK, Continue, Yes, then type the password sterennos (the keyboard is QWERTY there).",
    "Firmware updates are available",
    "Open Firmware",
    "Take care of the battery",
    "Stop charging at 80% when the laptop stays plugged in: the battery lasts longer.",
    // (the row that names them when there are several)
    "{} thing to look at on this computer",
    "{} things to look at on this computer",
    "Internet connection",
    "Firmware",
    "Battery",
    "Show",
    "Screen scale",
    "Text and windows too small or too big? Change the scale of the screen.",
    "Display settings",
    "Display",
    "Large: the text, the pointer and the windows get bigger at once.",
    "Normal",
    "Large",
    // Try
    "Try",
    "Turn on",
    "Turn off",
    // Ready
    "Everything updates by itself",
    "Your look is set.",
    "Your apps are installing: {} of {}.",
    "Your apps are installed.",
    "Updates happen in the background and apply at the next restart.",
    "Who uses this computer?",
    "An account for each person. For the children: screen time, allowed sites and apps.",
    "Set up",
    "Bring your things",
    "Files, photos from a phone, bookmarks and email from before",
    "Show me how",
    "Protect your files",
    "An automatic copy of your files, on a USB drive, your network or online.",
    "Sterenn OS guide",
    "This tour stays in your apps as “First steps”, next to “Keyboard shortcuts”.",
    // Files that do not install here
    "“{}” does not install here",
    "This is a Windows program. On Sterenn OS, apps come from COSMIC Store: most well-known apps are there, or a good alternative.",
    "This is a package for Debian and Ubuntu. On Sterenn OS, apps come from COSMIC Store: most well-known apps are there, or a good alternative.",
    "This is a package for Fedora. Sterenn OS’s system is a read-only image: apps come from COSMIC Store instead. Most well-known apps are there, or a good alternative.",
    "Search for “{}” in COSMIC Store",
    "Open COSMIC Store",
    "A Windows program with no equivalent? Bottles, in COSMIC Store, runs some of them.",
    "Open with Bottles",
    "See the equivalents of Windows programs",
    "For advanced users: distrobox installs it in a container of another distribution.",
    // Keyboard shortcuts
    "Keyboard shortcuts",
    "Super is the key with the Windows logo on most keyboards.",
    "Change them in Settings",
    "Escape closes this window.",
];

/// Every text of the tours and windows, for the translation check
pub(super) fn all_texts() -> Vec<&'static str> {
    let mut texts: Vec<&'static str> = TEXTS.to_vec();
    texts.extend(failure::TEXTS);
    texts.extend(units::TEXTS);
    texts.extend(readiness::TEXTS);
    texts.extend(tour_child::TEXTS);
    texts.extend(tour_child::app_captions());
    texts.extend(missions::texts());
    texts.extend(tour_desktop::texts());
    for origin in Origin::ALL {
        let (_, name, caption) = origin.card();
        // (names of operating systems are not translated)
        if origin == Origin::Phone {
            texts.push(name);
        }
        texts.push(caption);
    }
    texts.extend(apps::texts());
    for thing in Try::ALL {
        let (title, caption) = thing.texts();
        texts.extend([title, caption]);
    }
    texts.extend(KEY_LABELS);
    for (heading, rows) in SHORTCUTS {
        texts.push(heading);
        texts.extend(rows.iter().map(|(_, description)| *description));
    }
    let origins = [
        None,
        Some(Origin::Windows),
        Some(Origin::Mac),
        Some(Origin::Linux),
        Some(Origin::Phone),
    ];
    for row in belongings_rows() {
        texts.extend([row.title, row.caption]);
        texts.extend(row.button.map(|(label, _)| label));
    }
    // (A child's tour: every page and every row, with every rule on)
    let child = Child::sample();
    for (mode, origin, experienced, child) in origins
        .iter()
        .flat_map(|origin| {
            [
                (Mode::FirstSteps, *origin, false, None),
                (Mode::FirstSteps, *origin, true, None),
            ]
        })
        .chain([
            (Mode::Live, None, false, None),
            (Mode::FirstSteps, None, false, Some(&child)),
        ])
    {
        for page in pages(&mode, origin, experienced, child) {
            texts.push(page.title);
            texts.extend(page.description);
            texts.extend(page.note);
            texts.extend(page.button_after.map(|(label, _)| label));
            match page.body {
                Body::Highlights(highlights) => {
                    for highlight in highlights {
                        texts.extend([highlight.title, highlight.caption]);
                    }
                }
                Body::Rows(rows) | Body::Essentials(rows) => {
                    for row in rows {
                        texts.extend([row.title, row.caption]);
                        texts.extend(row.button.map(|(label, _)| label));
                    }
                }
                _ => {}
            }
        }
    }
    let mut seen = BTreeSet::new();
    texts.retain(|text| seen.insert(*text));
    texts
}

// (Control Center's tests measure their texts with it too)
#[cfg(test)]
#[path = "text_width.rs"]
pub(super) mod text_width;

#[cfg(test)]
mod tests {
    /// The live tour's "What you get" cards fill both columns, and no more
    /// rows than the window holds without scrolling (five)
    #[test]
    fn highlights_fill_two_columns() {
        let cards = super::HIGHLIGHTS.len();
        assert_eq!(cards % 2, 0, "{cards} cards leave a hole");
        assert!(cards <= 10, "{cards} cards do not fit without scrolling");
    }

    /// Each card's caption holds on its two lines, in every language: as
    /// long as the longest that showed whole (Spanish, 451 px at 12 px)
    #[test]
    fn highlight_captions_fit() {
        use super::text_width::{catalogs, in_catalog, width};
        let mut cut = Vec::new();
        for (lang, catalog) in &catalogs("po") {
            for highlight in super::HIGHLIGHTS {
                let shown = in_catalog(catalog, highlight.caption);
                if width(shown, 12.0) > 452.0 {
                    cut.push(format!("{lang}: {shown}"));
                }
            }
        }
        assert!(cut.is_empty(), "cut on their card: {cut:#?}");
    }

    /// Where the person comes from is read back from its key, and each
    /// gets a comparison with what they know: a phone too
    #[test]
    fn origins() {
        use super::*;
        for origin in Origin::ALL {
            assert_eq!(Origin::from_key(origin.key()), Some(origin));
            let Body::Rows(rows) = bearings(Some(origin)).body else {
                panic!("{origin:?}: no comparison");
            };
            // (Windows has the most: six rows fit without scrolling)
            assert!(rows.len() <= 6, "{origin:?}: {} rows", rows.len());
        }
        assert!(matches!(bearings(None).body, Body::Try));
    }
}
