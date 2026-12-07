// The tools of Sterenn OS Tools (tools.rs): each one's name on the command
// line, its texts, its symbol, its part of the guide and the command that
// does the same, and the groups of tiles of the toolbox (overview.rs).

/// A tool: a tile on the toolbox, then its own page
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Update,
    Apps,
    WebApps,
    Space,
    Backup,
    Print,
    /// A drawing tablet: its tile only while one is plugged in, or when
    /// OpenTabletDriver is installed
    Tablet,
    Transfer,
    /// An Android phone linked with KDE Connect, an iPhone with LocalSend
    Phone,
    Inside,
    Battery,
    Disks,
    Look,
    /// The account's picture (tools_picture.rs): no tile, one level down
    /// from Make it yours
    Picture,
    Nvidia,
    Fonts,
    /// Opens the Parental controls app (no page of its own)
    Parental,
    Rollback,
    Repair,
    Help,
    Advanced,
}

/// The tools a family uses most, in order: the first CARDS of them shown
/// are the toolbox's big cards (Parental controls shows only to parents:
/// Web apps takes its place for the others). Not Update: it runs by
/// itself, and the status card says when it needs someone.
pub const ESSENTIALS: &[Tool] = &[
    Tool::Apps,
    Tool::Backup,
    Tool::Parental,
    Tool::Look,
    Tool::WebApps,
    Tool::Space,
];
pub const CARDS: usize = 4;

/// The toolbox's groups, a column each under the cards, in order: every
/// tool with a tile (one shown as a card is left out of its column;
/// Advanced: a button under them). No column is longer than five rows
/// whatever the computer shows, so that the toolbox never scrolls in the
/// window COSMIC opens on a 1080p screen (693 px high).
pub const GROUPS: &[(&str, &[Tool])] = &[
    (
        "Apps and files",
        &[
            Tool::Apps,
            Tool::WebApps,
            Tool::Backup,
            Tool::Phone,
            Tool::Space,
            Tool::Transfer,
            Tool::Disks,
        ],
    ),
    (
        // Its updates, the people and the look, then the machine. Your
        // picture is in Make it yours.
        "My computer",
        &[
            Tool::Update,
            Tool::Parental,
            Tool::Look,
            Tool::Print,
            Tool::Tablet,
            Tool::Inside,
            Tool::Battery,
            Tool::Nvidia,
        ],
    ),
    (
        "When something is wrong",
        &[Tool::Rollback, Tool::Repair, Tool::Help],
    ),
];

impl Tool {
    pub const ALL: [Tool; 21] = [
        Tool::Update,
        Tool::Apps,
        Tool::WebApps,
        Tool::Space,
        Tool::Backup,
        Tool::Print,
        Tool::Tablet,
        Tool::Transfer,
        Tool::Phone,
        Tool::Inside,
        Tool::Battery,
        Tool::Disks,
        Tool::Look,
        Tool::Picture,
        Tool::Nvidia,
        Tool::Fonts,
        Tool::Parental,
        Tool::Rollback,
        Tool::Repair,
        Tool::Help,
        Tool::Advanced,
    ];

    /// Its name on the command line (--tool NAME)
    pub fn name(self) -> &'static str {
        match self {
            Tool::Update => "update",
            Tool::Apps => "apps",
            Tool::WebApps => "web-apps",
            Tool::Space => "space",
            Tool::Backup => "backup",
            Tool::Print => "print",
            Tool::Tablet => "tablet",
            Tool::Transfer => "transfer",
            Tool::Phone => "phone",
            Tool::Inside => "inside",
            Tool::Battery => "battery",
            Tool::Disks => "disks",
            Tool::Look => "look",
            Tool::Picture => "picture",
            Tool::Nvidia => "nvidia",
            Tool::Fonts => "fonts",
            Tool::Parental => "parental-controls",
            Tool::Rollback => "rollback",
            Tool::Repair => "repair",
            Tool::Help => "help",
            Tool::Advanced => "advanced",
        }
    }

    /// Its title, what it does (under the title), and its tile's caption
    /// until its state is known. The first steps tour's titles where it
    /// shows the same thing (Protect your files, Make it yours).
    pub fn texts(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Tool::Update => (
                "Update",
                "Sterenn OS updates itself in the background. A new version starts at the next restart, without interrupting you.",
                "System, apps and devices",
            ),
            // A selection, not a store: COSMIC Store has the others (its
            // row under the tiles)
            Tool::Apps => (
                "Install apps",
                "A selection, not a store: for each need, the best-known apps.",
                "The best known, by need",
            ),
            Tool::WebApps => (
                "Web apps",
                "Your favorite sites in their own window, with their icon in your apps and the dock.",
                "WhatsApp, Netflix, Gmail…",
            ),
            Tool::Space => (
                "Free up space",
                "Remove what nothing uses any more. Your files stay as they are.",
                "Disk space and the trash",
            ),
            Tool::Backup => (
                "Protect your files",
                "A copy of your files, made by itself every day: on a USB drive, another disk, your network or online.",
                "A copy of your files",
            ),
            Tool::Print => (
                "Print and scan",
                "Printers on the network or plugged in by USB show up by themselves. Add one or set it up here.",
                "Printers and scanners",
            ),
            Tool::Tablet => (
                "Drawing tablet",
                "For drawing apps such as Krita: the pen, its pressure and the tablet’s buttons.",
                "The pen and its buttons",
            ),
            Tool::Transfer => (
                "Change computers",
                "Take your settings, your apps and your files to another Sterenn OS computer.",
                "Settings, apps and files",
            ),
            Tool::Phone => (
                "Your phone",
                "Its photos, your files and its notifications, over your Wi-Fi.",
                "Photos, files, notifications",
            ),
            Tool::Inside => (
                "What’s inside",
                "What it is made of, its name, and how it starts.",
                "Name, processor, memory",
            ),
            Tool::Battery => (
                "Spare the battery",
                "Charging stops at 80 %: the battery lasts longer when the laptop stays plugged in.",
                "The battery charge limit",
            ),
            Tool::Disks => (
                "Other disks",
                "Turn on the ones you want open at every startup, without clicking them in Files.",
                "Disks open at startup",
            ),
            Tool::Look => (
                "Make it yours",
                "Your picture, dark or light, the size of the display and the layout of the desktop.",
                "Your picture, theme and layout",
            ),
            // The tour's words for the same choice. No tile: its caption
            // is Make it yours' row's (more_views.rs).
            Tool::Picture => (
                "Your picture",
                "On the login and lock screens. One click changes it.",
                "On the login screen",
            ),
            Tool::Nvidia => (
                "NVIDIA driver",
                "Use the NVIDIA edition of Sterenn OS, with NVIDIA’s own driver, for games and graphics apps.",
                "The graphics card’s driver",
            ),
            Tool::Fonts => (
                "Microsoft fonts",
                "Arial, Times New Roman, Verdana… for documents made on Windows.",
                "Arial, Times New Roman, Verdana…",
            ),
            Tool::Parental => (
                "Parental controls",
                "Screen time, bedtime, websites and apps, for each child.",
                "Screen time, bedtime, websites",
            ),
            Tool::Rollback => (
                "Go back",
                "Something wrong since the last update? Go back to the previous version. Your files and your own settings stay as they are.",
                "To the previous version",
            ),
            Tool::Repair => (
                "Repair",
                "Put back what is missing: the apps that come with Sterenn OS, the Sterenn OS look, your desktop settings.",
                "Apps, look, settings",
            ),
            Tool::Help => (
                "Get help",
                "Find answers, ask a question, or tell us what goes wrong.",
                "Guide, questions, report a problem",
            ),
            Tool::Advanced => (
                "For experienced users",
                "Nothing here is needed day to day. Useful when you know what you are doing.",
                "Channel, versions, firmware, virtual machines",
            ),
        }
    }

    pub fn title(self) -> &'static str {
        self.texts().0
    }

    /// Its symbol, on its tile and at the top of its page
    pub fn icon(self) -> &'static str {
        match self {
            Tool::Update => "software-update-available-symbolic",
            Tool::Apps => "software-store-symbolic",
            Tool::WebApps => "web-browser-symbolic",
            Tool::Space => "tool-brush-symbolic",
            Tool::Backup => "security-high-symbolic",
            Tool::Print => "printer-symbolic",
            Tool::Tablet => "input-tablet-symbolic",
            // Drawn for Sterenn OS (branding/icons/build.py)
            Tool::Transfer => "sterenn-tools-transfer-symbolic",
            Tool::Phone => "smartphone-symbolic",
            Tool::Inside => "computer-symbolic",
            Tool::Battery => "battery-level-80-symbolic",
            Tool::Disks => "drive-multidisk-symbolic",
            Tool::Look => "preferences-appearance-symbolic",
            Tool::Picture => "avatar-default-symbolic",
            Tool::Nvidia => "pci-card-symbolic",
            Tool::Fonts => "font-symbolic",
            Tool::Parental => "preferences-system-parental-controls-symbolic",
            Tool::Rollback => "edit-undo-symbolic",
            // The wrench and screwdriver, drawn for Sterenn OS too (a gear
            // says "settings" everywhere else)
            Tool::Repair => "sterenn-tools-maintenance-symbolic",
            Tool::Help => "help-browser-symbolic",
            Tool::Advanced => "preferences-other-symbolic",
        }
    }

    /// Its part of the guide on the site (the "?" button)
    pub fn docs(self) -> &'static str {
        match self {
            Tool::Update => "docs/updates/",
            Tool::Rollback => "docs/updates/#go-back",
            Tool::Apps => "docs/apps/#install-apps",
            Tool::WebApps => "docs/apps/#web-apps",
            Tool::Space => "docs/files/#free-up-space",
            Tool::Backup => "docs/files/#backup",
            Tool::Transfer => "docs/files/#change-computers",
            Tool::Phone => "docs/devices/#phone",
            Tool::Disks => "docs/files/#other-disks",
            Tool::Print => "docs/devices/#printers",
            Tool::Tablet => "docs/devices/#drawing-tablets",
            Tool::Inside => "docs/devices/#computer-name",
            Tool::Battery => "docs/devices/#battery",
            Tool::Look => "docs/look/#look",
            Tool::Picture => "docs/look/#picture",
            Tool::Nvidia => "docs/devices/#nvidia",
            Tool::Fonts => "docs/look/#fonts",
            Tool::Parental => "docs/parental/",
            Tool::Repair => "docs/troubleshooting/#repair",
            Tool::Help => "docs/troubleshooting/#help",
            Tool::Advanced => "docs/advanced/",
        }
    }

    /// The command that does the same, for experienced users
    pub fn command(self) -> Option<&'static str> {
        match self {
            // The same update as Download (see the guide's updates)
            Tool::Update => Some("ujust update"),
            Tool::Space => Some("ujust clean-system"),
            Tool::Battery => Some("ujust toggle-battery-limit"),
            Tool::Tablet => Some("ujust install-opentabletdriver"),
            Tool::Look => Some("ujust toggle-dark-mode"),
            // Its name and what it is made of; `hostnamectl hostname NAME`
            // renames it
            Tool::Inside => Some("hostnamectl"),
            Tool::Fonts => Some("ujust install-microsoft-fonts"),
            Tool::Nvidia => Some("ujust enroll-secure-boot-key"),
            Tool::Rollback => Some("sudo bootc rollback"),
            Tool::Repair => Some("ujust reset-cosmic-theme"),
            Tool::Help => Some("ujust report-bug"),
            Tool::Advanced => Some("ujust"),
            _ => None,
        }
    }
}

/// Every text of the tools and of their groups, for the translation check
pub fn texts() -> Vec<&'static str> {
    let mut texts: Vec<&'static str> = GROUPS.iter().map(|(title, _)| *title).collect();
    for tool in Tool::ALL {
        let (title, what, caption) = tool.texts();
        texts.extend([title, what, caption]);
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool left out of the list would lose its name on the command line
    /// and the check of its texts
    #[test]
    fn lists_every_tool_once() {
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            assert!(!Tool::ALL[..i].contains(&tool), "{tool:?} is listed twice");
            assert!(!tool.name().is_empty());
        }
        for (_, tools) in GROUPS {
            for tool in *tools {
                assert!(Tool::ALL.contains(tool), "{tool:?} is not in Tool::ALL");
            }
        }
        for tool in ESSENTIALS {
            assert!(
                GROUPS.iter().any(|(_, tools)| tools.contains(tool)),
                "{tool:?} has no group"
            );
        }
    }

    /// No column is longer than five rows (the toolbox fits at 693 px),
    /// whether the backups (no Déjà Dup) or Parental controls (not a parent)
    /// are there or not: the next essentials take their cards. Only a laptop
    /// with an NVIDIA card and a drawing tablet plugged in gets a sixth row
    /// (the toolbox then scrolls a little).
    #[test]
    fn columns_stay_short() {
        let maybe = [Tool::Backup, Tool::Parental];
        let devices = [
            None,
            Some(Tool::Battery),
            Some(Tool::Nvidia),
            Some(Tool::Tablet),
        ];
        for gone in [&[][..], &maybe[..1], &maybe[1..], &maybe[..]] {
            for device in devices {
                let shown = |tool: &&Tool| !gone.contains(tool) && Some(**tool) != device;
                let cards: Vec<&Tool> = ESSENTIALS.iter().filter(shown).take(CARDS).collect();
                assert_eq!(cards.len(), CARDS);
                let most = if device.is_none() { 6 } else { 5 };
                for (group, tools) in GROUPS {
                    let rows = tools
                        .iter()
                        .filter(shown)
                        .filter(|tool| !cards.contains(tool))
                        .count();
                    assert!(
                        rows <= most,
                        "{group} without {gone:?} {device:?}: {rows} rows"
                    );
                }
            }
        }
    }
}
