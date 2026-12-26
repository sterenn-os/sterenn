// The tools of Control Center (tools.rs): each one's name on the command
// line, its texts, its symbol, its part of the guide and the command that
// does the same, and the menu's entries, each with its tools
// (tools_menu.rs).

/// A tool: a row on its theme's page, or an entry of the menu, then its
/// own page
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
    /// Someone close sees the screen, with RustDesk (tools_remote.rs), not
    /// on a child's account
    RemoteHelp,
    Advanced,
}

/// The menu's entries, in order (tools_menu.rs). A theme's page lists its
/// tools, each saying how things are, with its own action on its row.
/// Install apps, Make it yours and Advanced are the tool's page itself.
/// Tools opens on The essentials: what to keep an eye on. Your computer is
/// the machine itself, Devices what is plugged in or connected to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Essentials,
    Apps,
    Look,
    Devices,
    Computer,
    Trouble,
    Advanced,
}

pub const SECTIONS: [Section; 7] = [
    Section::Essentials,
    Section::Apps,
    Section::Look,
    Section::Devices,
    Section::Computer,
    Section::Trouble,
    Section::Advanced,
];

/// The menu's texts, and the first line of the themes' pages (Your
/// computer's says whether anything needs attention, tools_menu.rs)
const SECTION_TEXTS: &[&str] = &[
    "The essentials",
    "Devices",
    "Your computer",
    "When something is wrong",
    "What you plug in or connect to this computer.",
    "Its name, what it is made of, and changing computers.",
    "Go back, repair, or ask for help.",
    "Printer, phone",
    "Its name and what’s inside",
    "Repair, get help",
    "Versions, BIOS, tools",
];

impl Section {
    /// The tool whose page the entry opens. None: the theme's own page,
    /// its tools listed
    pub fn page(self) -> Option<Tool> {
        match self {
            Section::Apps => Some(Tool::Apps),
            Section::Look => Some(Tool::Look),
            Section::Advanced => Some(Tool::Advanced),
            Section::Essentials | Section::Devices | Section::Computer | Section::Trouble => None,
        }
    }

    /// Its tools: the rows of its page, in order, each shown when it
    /// applies to this computer (the tile says Hidden otherwise). Under a
    /// tool's page, the tools one level down (Web apps and Microsoft
    /// fonts under Install apps, Your picture under Make it yours)
    pub fn tools(self) -> &'static [Tool] {
        match self {
            // What to keep an eye on: they say when they need you
            Section::Essentials => &[Tool::Update, Tool::Backup, Tool::Parental, Tool::Space],
            Section::Apps => &[Tool::Apps, Tool::WebApps, Tool::Fonts],
            Section::Look => &[Tool::Look, Tool::Picture],
            // What is plugged in or connected to the computer
            Section::Devices => &[Tool::Print, Tool::Phone, Tool::Tablet],
            // The machine itself (its name above the rows, tools_menu.rs)
            Section::Computer => &[
                Tool::Inside,
                Tool::Battery,
                Tool::Nvidia,
                Tool::Disks,
                Tool::Transfer,
            ],
            Section::Trouble => &[Tool::Rollback, Tool::Repair, Tool::Help, Tool::RemoteHelp],
            Section::Advanced => &[Tool::Advanced],
        }
    }

    /// The entry a tool is under
    pub fn of(tool: Tool) -> Section {
        SECTIONS
            .into_iter()
            .find(|section| section.tools().contains(&tool))
            .unwrap_or(Section::Essentials)
    }

    /// Its name in the menu (a text of the catalog): the tool's own when
    /// the entry opens a tool
    pub fn title(self) -> &'static str {
        match (self, self.page()) {
            (_, Some(tool)) => tool.title(),
            (Section::Essentials, _) => "The essentials",
            (Section::Devices, _) => "Devices",
            (Section::Computer, _) => "Your computer",
            _ => "When something is wrong",
        }
    }

    /// The first line of a theme's page
    pub fn lead(self) -> &'static str {
        match self {
            Section::Devices => "What you plug in or connect to this computer.",
            Section::Computer => "Its name, what it is made of, and changing computers.",
            Section::Trouble => "Go back, repair, or ask for help.",
            _ => "",
        }
    }

    /// What its tile says when all is well (tools_tiles.rs): a few words of
    /// what it holds, the tool's own when it opens one
    pub fn caption(self) -> &'static str {
        match self {
            Section::Apps => Tool::Apps.texts().2,
            Section::Look => Tool::Look.texts().2,
            Section::Devices => "Printer, phone",
            Section::Computer => "Its name and what’s inside",
            Section::Trouble => "Repair, get help",
            Section::Advanced => "Versions, BIOS, tools",
            // (a tile for each of its tools)
            Section::Essentials => "",
        }
    }

    /// Its symbol, in the menu and on its page: its own, not the one of a
    /// tool on its page (one symbol for one thing)
    pub fn icon(self) -> &'static str {
        match self {
            Section::Essentials => "go-home-symbolic",
            Section::Apps => "software-store-symbolic",
            Section::Look => "preferences-appearance-symbolic",
            Section::Devices => "devices-symbolic",
            Section::Computer => "computer-symbolic",
            Section::Trouble => "sterenn-tools-maintenance-symbolic",
            Section::Advanced => "utilities-terminal-symbolic",
        }
    }
}

impl Tool {
    pub const ALL: [Tool; 22] = [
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
        Tool::RemoteHelp,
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
            Tool::RemoteHelp => "remote-help",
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
                "Updates come by themselves and apply at the next restart.",
                "System, apps and devices",
            ),
            // A selection, not a store: COSMIC Store has the others (its
            // row under the tiles)
            Tool::Apps => (
                "Install apps",
                "The best-known apps, for each need.",
                "The best known, by need",
            ),
            Tool::WebApps => (
                "Web apps",
                "Your favorite sites, in their own window.",
                "WhatsApp, Netflix, Gmail…",
            ),
            Tool::Space => (
                "Free up space",
                "Remove what nothing uses any more. Your files stay.",
                "Disk space and the trash",
            ),
            Tool::Backup => (
                "Protect your files",
                "A copy of the family’s files on a USB drive.",
                "A copy of your files",
            ),
            Tool::Print => (
                "Print and scan",
                "Most printers show up by themselves.",
                "Printers and scanners",
            ),
            Tool::Tablet => (
                "Drawing tablet",
                "The pen and the buttons of a drawing tablet.",
                "The pen and its buttons",
            ),
            Tool::Transfer => (
                "Change computers",
                "Take your settings, apps and files to another computer.",
                "Settings, apps and files",
            ),
            Tool::Phone => (
                "Your phone",
                "Photos, files and notifications, over Wi-Fi.",
                "Photos, files, notifications",
            ),
            Tool::Inside => (
                "What’s inside",
                "What it is made of and how it starts.",
                "Processor, memory, storage",
            ),
            Tool::Battery => (
                "Spare the battery",
                "The battery lasts longer when the laptop stays plugged in.",
                "The battery charge limit",
            ),
            Tool::Disks => (
                "Other disks",
                "Disks to open at every startup.",
                "Disks open at startup",
            ),
            Tool::Look => (
                "Make it yours",
                "Your picture, the wallpaper, the theme and the layout.",
                "Your picture, theme and layout",
            ),
            // The tour's words for the same choice. No tile: its caption
            // is Make it yours' row's (more_views.rs).
            Tool::Picture => (
                "Your picture",
                "On the login and lock screens.",
                "On the login screen",
            ),
            Tool::Nvidia => (
                "NVIDIA driver",
                "NVIDIA’s own driver, for games and graphics apps.",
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
                "Back to the previous version. Your files stay.",
                "Back to the previous version",
            ),
            Tool::Repair => (
                "Repair",
                "Put back what is missing.",
                "An app that came with Sterenn OS or its look is gone?",
            ),
            Tool::Help => (
                "Get help",
                "Find answers, ask a question, or tell us what goes wrong.",
                "The guide, a question to ask, a problem to report",
            ),
            Tool::RemoteHelp => (
                "Get help from someone close",
                "Someone you trust sees your screen and guides you.",
                "Someone you trust sees your screen and guides you",
            ),
            Tool::Advanced => (
                "Advanced",
                "Nothing here is needed day to day.",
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
            Tool::Inside => "cpu-symbolic",
            Tool::Battery => "battery-level-80-symbolic",
            Tool::Disks => "drive-multidisk-symbolic",
            Tool::Look => "preferences-appearance-symbolic",
            Tool::Picture => "avatar-default-symbolic",
            Tool::Nvidia => "pci-card-symbolic",
            // (the symbol of the fonts in its rows)
            Tool::Fonts => "font-x-generic-symbolic",
            Tool::Parental => "preferences-system-parental-controls-symbolic",
            Tool::Rollback => "edit-undo-symbolic",
            // (the wrench and screwdriver are When something is wrong's)
            Tool::Repair => "view-refresh-symbolic",
            Tool::Help => "help-browser-symbolic",
            Tool::RemoteHelp => "preferences-desktop-remote-desktop-symbolic",
            Tool::Advanced => "utilities-terminal-symbolic",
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
            Tool::RemoteHelp => "docs/troubleshooting/#remote-help",
            Tool::Advanced => "docs/advanced/",
        }
    }
}

/// Every text of the tools and of the menu, for the translation check
pub fn texts() -> Vec<&'static str> {
    let mut texts: Vec<&'static str> = SECTION_TEXTS.to_vec();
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
    /// and the check of its texts. Every tool is under one entry of the
    /// menu, and only one
    #[test]
    fn lists_every_tool_once() {
        for (i, tool) in Tool::ALL.into_iter().enumerate() {
            assert!(!Tool::ALL[..i].contains(&tool), "{tool:?} is listed twice");
            assert!(!tool.name().is_empty());
            let under: Vec<Section> = SECTIONS
                .into_iter()
                .filter(|section| section.tools().contains(&tool))
                .collect();
            assert_eq!(under.len(), 1, "{tool:?} is under {under:?}");
        }
        for section in SECTIONS {
            if let Some(tool) = section.page() {
                assert_eq!(Section::of(tool), section);
            }
            assert!(SECTION_TEXTS.contains(&section.title()) || section.page().is_some());
            assert!(
                section.page().is_some()
                    || section == Section::Essentials
                    || SECTION_TEXTS.contains(&section.lead())
            );
        }
    }

    /// One symbol for one thing: a theme's page and the tools listed on the
    /// themes' pages each have their own
    #[test]
    fn one_symbol_for_one_thing() {
        let mut symbols: Vec<(&str, String)> = SECTIONS
            .into_iter()
            .filter(|section| section.page().is_none())
            .map(|section| (section.icon(), format!("{section:?}")))
            .collect();
        for section in SECTIONS {
            for tool in section.tools() {
                symbols.push((tool.icon(), format!("{tool:?}")));
            }
        }
        for (i, (symbol, of)) in symbols.iter().enumerate() {
            let twice = symbols[..i].iter().find(|(other, _)| other == symbol);
            assert!(
                twice.is_none(),
                "{symbol}: {of} and {:?}",
                twice.map(|(_, of)| of)
            );
        }
    }

    /// A theme's page stays short: six rows of tools at most, whatever
    /// this computer shows (The essentials: a parent's, with backups.
    /// Your computer: a laptop with an NVIDIA card and other disks,
    /// Devices: a drawing tablet, with its list of Settings pages)
    #[test]
    fn theme_pages_stay_short() {
        for section in SECTIONS {
            if section.page().is_none() {
                assert!(
                    section.tools().len() <= 6,
                    "{section:?}: {} rows",
                    section.tools().len()
                );
            }
        }
    }
}
