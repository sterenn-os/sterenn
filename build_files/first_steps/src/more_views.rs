// The pages of Tools' tools (more.rs): Inside, Battery, NVIDIA, Advanced,
// the apps lists, Look and Repair. more.rs keeps what they show
// (more_state.rs), runs their jobs (more_jobs.rs) and holds the rows they
// share.

use super::*;
use crate::i18n::tr_n;
use crate::tool_list::Tool;
use crate::tools_details::with_command;

impl Page {
    /// What the computer is made of, its version of Sterenn OS and how it
    /// starts (its name is at the top of Your computer)
    pub(super) fn inside<'a>(&'a self, state: &'a State) -> Element<'a, Message> {
        let hw = crate::hardware::hardware();
        // What it is made of: always there, so the page is never empty
        let model = match (&hw.virtual_machine, hw.model.is_empty()) {
            (Some(hypervisor), _) => fill(tr("Virtual machine ({})"), hypervisor),
            (None, false) => hw.model.clone(),
            (None, true) => tr("Unknown").to_owned(),
        };
        let mut processor: Vec<String> = Vec::new();
        if !hw.cpu.is_empty() {
            processor.push(hw.cpu.clone());
        }
        match hw.cores {
            0 => {}
            n => processor.push(fill(tr_n("{} core", "{} cores", n as u64), &n.to_string())),
        }
        if hw.memory_gb > 0 {
            processor.push(fill(tr("{} GB of memory"), &hw.memory_gb.to_string()));
        }
        let processor = if processor.is_empty() {
            tr("Unknown").to_owned()
        } else {
            processor.join(", ")
        };
        let graphics = match (hw.gpus.is_empty(), state.nvidia) {
            (true, _) => tr("Unknown").to_owned(),
            // NVIDIA: the row under it says which driver
            (false, Some(NvidiaCard::Offered | NvidiaCard::Ready | NvidiaCard::InUse)) => {
                hw.gpus.join(", ")
            }
            (false, Some(NvidiaCard::Older) | None) => fill(
                tr("{}. Its driver comes with Linux: nothing to install."),
                &hw.gpus.join(", "),
            ),
        };
        let startup = match hw.boot {
            Boot::Bios => "Legacy BIOS",
            Boot::Uefi(Some(true)) => "UEFI, Secure Boot on",
            Boot::Uefi(Some(false)) => "UEFI, Secure Boot off",
            Boot::Uefi(None) => "UEFI",
        };
        // The disk the files are on: its size, and what is free
        let storage = match &state.storage {
            Some(disk) if disk.total > 0 => fill(
                &fill(tr("{}, {} free"), &crate::units::size(disk.total)),
                &crate::units::size(disk.free),
            ),
            _ => tr("Unknown").to_owned(),
        };
        // Sterenn OS Polaris: version of 30 November (F45.20261130.1)
        let name = state.release.as_deref().map_or_else(
            || "Sterenn OS".to_owned(),
            |name| format!("Sterenn OS {name}"),
        );
        let system = state
            .version
            .as_deref()
            .map_or_else(|| tr("Unknown").to_owned(), crate::when::version_full);
        let inside = settings::section()
            .add(info_row("computer-symbolic", "Model", model))
            .add_maybe(self.asus_row(state))
            .add(info_row(
                "power-profile-performance-symbolic",
                "Processor and memory",
                processor,
            ))
            .add(info_row(
                "applications-graphics-symbolic",
                "Graphics card",
                graphics,
            ));
        // (In the trial session the files are in memory, not on the disk)
        let inside = if sterenn_apps::live::session() {
            inside
        } else {
            inside.add(info_row("drive-harddisk-symbolic", "Storage", storage))
        };
        inside
            .add(
                settings::item_row(vec![
                    state_icon("sterenn-logo-symbolic", false),
                    two_lines(row_title(name).into(), system),
                ])
                .spacing(theme::spacing().space_s),
            )
            .add(info_row(
                "system-shutdown-symbolic",
                "Startup",
                tr(startup).to_owned(),
            ))
            .into()
    }

    /// The battery charge limit and how it works, or why there is nothing
    /// to set
    pub(super) fn battery<'a>(&self, state: &State) -> Element<'a, Message> {
        match state.battery_limit {
            Some(on) => with_steps(
                with_command(
                    switch_row(
                        state_row(
                            Standing::Plain("battery-level-80-symbolic"),
                            tr("Battery charge limit").to_owned(),
                            tr(if on {
                                "Charging stops at 80%."
                            } else {
                                "Off: charges to 100%."
                            })
                            .to_owned(),
                            self.toggler(on, Job::BatteryLimit),
                        ),
                        tr("Battery charge limit"),
                        self.flip(on, Job::BatteryLimit),
                    ),
                    Job::BatteryLimit(!on).terminal(),
                ),
                crate::tool_steps::BATTERY,
            ),
            None => settings::section()
                .add(self.row(
                    "battery-missing-symbolic",
                    "Battery charge limit",
                    "No battery on this computer: nothing to set.",
                    widget::space::horizontal().width(0).into(),
                ))
                .into(),
        }
    }

    /// Microsoft fonts: installed or not, and how it works
    pub(super) fn fonts<'a>(&self, state: &State) -> Element<'a, Message> {
        let (title, caption) = if state.fonts {
            (
                tr("Installed.").trim_end_matches('.'),
                "Every app of your account can use them.",
            )
        } else {
            (
                tr("Not installed"),
                "Without them, documents made on Windows can look different.",
            )
        };
        with_steps(
            with_command(
                state_row(
                    Standing::Plain("font-x-generic-symbolic"),
                    title.to_owned(),
                    tr(caption).to_owned(),
                    self.install(state.fonts, Job::Fonts),
                ),
                Job::Fonts(!state.fonts).terminal(),
            ),
            crate::tool_steps::FONTS,
        )
    }

    /// What the row of the NVIDIA driver says
    pub(super) fn nvidia_summary(&self, state: &State) -> Summary {
        match (state.nvidia, state.driver_key) {
            (Some(NvidiaCard::InUse | NvidiaCard::Ready), Some(DriverKey::Missing)) => {
                Summary::Warns(tr("Its driver waits for your OK.").to_owned())
            }
            (Some(NvidiaCard::Offered), _) if self.busy == Some(Job::Nvidia) => {
                Summary::Working(tr("Downloading the NVIDIA edition…").to_owned())
            }
            // (to who can install it)
            (Some(NvidiaCard::Offered), _) if crate::system::is_admin() => {
                Summary::Offers(tr("NVIDIA’s own driver is available").to_owned())
            }
            (Some(NvidiaCard::Offered), _) => {
                Summary::Says(tr("The open driver is in use.").to_owned())
            }
            (Some(NvidiaCard::Ready), _) | (Some(NvidiaCard::InUse), Some(DriverKey::Queued)) => {
                Summary::Says(tr("NVIDIA’s driver starts at the next restart").to_owned())
            }
            // Nothing to do: no row (the search still finds its page)
            (Some(NvidiaCard::InUse | NvidiaCard::Older) | None, _) => Summary::Hidden,
        }
    }

    /// The NVIDIA edition and its driver key: where things stand, and the
    /// steps that go with it
    pub(super) fn nvidia<'a>(&'a self, state: &'a State) -> Element<'a, Message> {
        use crate::tool_steps::{NVIDIA_IN_USE, NVIDIA_SWITCH};
        let none = || widget::space::horizontal().width(0).into();
        let trimmed = |text: &'static str| tr(text).trim_end_matches('.').to_owned();
        let (row, steps) = match (state.nvidia, state.driver_key) {
            (Some(NvidiaCard::InUse), None) => (
                state_row(
                    Standing::Good,
                    trimmed("Installed and in use."),
                    tr("You use the NVIDIA edition, with NVIDIA’s own driver.").to_owned(),
                    none(),
                ),
                NVIDIA_IN_USE,
            ),
            (Some(NvidiaCard::InUse | NvidiaCard::Ready), Some(DriverKey::Missing)) => {
                return driver_key_steps(with_command(
                    state_row(
                        Standing::Warns,
                        tr("NVIDIA’s driver waits for your OK").to_owned(),
                        tr("Secure Boot does not let it load yet.").to_owned(),
                        self.button(Job::DriverKey, "Allow", true),
                    ),
                    Job::DriverKey.terminal(),
                ));
            }
            (Some(NvidiaCard::InUse | NvidiaCard::Ready), key) => {
                let asks = key.is_some();
                let row = state_row(
                    Standing::Plain("system-reboot-symbolic"),
                    tr("NVIDIA’s driver starts at the next restart").to_owned(),
                    tr(if asks {
                        "A blue screen asks for your OK first."
                    } else {
                        "It is downloaded and ready."
                    })
                    .to_owned(),
                    none(),
                );
                return if asks {
                    driver_key_steps(row)
                } else {
                    settings::section().add(row).into()
                };
            }
            (Some(NvidiaCard::Offered), _) => (
                state_row(
                    Standing::Plain("pci-card-symbolic"),
                    tr("NVIDIA’s own driver is available").to_owned(),
                    tr("Faster for games and 3D. About 2 GB to download.").to_owned(),
                    self.button(Job::Nvidia, "Use it", true),
                ),
                NVIDIA_SWITCH,
            ),
            (Some(NvidiaCard::Older), _) => {
                let caption =
                    "The right one for this card: NVIDIA’s own starts at the GTX 16 series.";
                return settings::section()
                    .add(state_row(
                        Standing::Good,
                        trimmed("The open driver is in use."),
                        tr(caption).to_owned(),
                        none(),
                    ))
                    .into();
            }
            (None, _) => {
                return settings::section()
                    .add(self.row(
                        "pci-card-symbolic",
                        "NVIDIA graphics card",
                        "No NVIDIA graphics card in this computer: its open driver is already the right one.",
                        none(),
                    ))
                    .into();
            }
        };
        with_steps(row, steps)
    }

    /// Advanced: the firmware settings, virtual machines,
    /// FlatPark
    pub(super) fn advanced<'a>(&'a self, state: &'a State) -> Element<'a, Message> {
        let firmware = if state.efi {
            with_command(
                self.row(
                    "preferences-system-symbolic",
                    "Firmware settings (BIOS/UEFI)",
                    "Boot order, virtualization, Secure Boot…",
                    self.button(Job::Firmware, "Restart", false),
                ),
                Job::Firmware.terminal(),
            )
        } else {
            self.row(
                "preferences-system-symbolic",
                "Firmware settings (BIOS/UEFI)",
                "Legacy BIOS: press the key shown when it powers on, often F2, F10 or Del.",
                widget::space::horizontal().width(0).into(),
            )
        };
        settings::section()
            .title(tr("Tools"))
            .add(firmware)
            .add(with_command(
                self.row(
                    "computer-symbolic",
                    "Virtual machines",
                    "virt-manager: Windows or Linux in a window.",
                    self.install(state.vms, Job::Vms),
                ),
                Job::Vms(!state.vms).terminal(),
            ))
            // (the same tools, and Lima, in a terminal menu:
            // tests/check-dev-tools.py)
            .add(with_command(
                self.row(
                    "utilities-terminal-symbolic",
                    "Development tools",
                    "Code editors, languages and containers, in Install apps.",
                    widget::button::standard(tr("Show"))
                        .on_press(Message::DevTools)
                        .into(),
                ),
                "ujust install-dev-tools",
            ))
            .add(with_command(
                self.switch(
                    "software-store-symbolic",
                    "FlatPark",
                    "More apps in COSMIC Store, from outside Flathub. Less checked.",
                    state.flatpark,
                    Job::FlatPark,
                ),
                Job::FlatPark(!state.flatpark).terminal(),
            ))
            .into()
    }

    /// The kinds of apps as tiles (the web apps' one names `web_apps`, the
    /// sites added), then the way to COSMIC Store for any other app (a
    /// selection, not a store), or the list of the category opened
    pub(super) fn software<'a>(
        &'a self,
        state: &'a State,
        web_apps: &[String],
    ) -> Element<'a, Message> {
        if let Some(n) = self.open {
            return self.list(state, n);
        }
        let tiles = CATEGORIES
            .iter()
            .enumerate()
            .map(|(n, category)| {
                // The kind being installed says so. The others open
                // meanwhile
                let open = Some(Message::ListOpen(Some(n)));
                match self.applying_caption(state) {
                    Some(caption) if self.applying == Some(n) => {
                        apps::working_tile(category, caption, open)
                    }
                    _ => apps::tile(
                        category,
                        apps::tile_caption(category, &BTreeSet::new(), &state.installed[n]),
                        open,
                    ),
                }
            })
            .collect();
        let cosmic_theme::Spacing {
            space_s, space_m, ..
        } = theme::spacing();
        // Any other app: COSMIC Store, with its own icon
        let store = settings::section()
            .add(
                settings::item_row(vec![
                    widget::icon::from_name(STORE_ICON).size(32).into(),
                    label(tr(STORE_TITLE), tr(STORE_CAPTION).to_owned()),
                    widget::button::standard(open_title(STORE))
                        .on_press(Message::OpenStore)
                        .into(),
                ])
                .spacing(space_s),
            )
            // Fonts for documents made on Windows: installed like an app (its
            // own page, one level down, says more)
            .add(with_command(
                settings::item_row(vec![
                    widget::container(crate::common::symbol("font-x-generic-symbolic", 24))
                        .center(Length::Fixed(32.0))
                        .into(),
                    label(
                        tr(Tool::Fonts.title()),
                        tr(Tool::Fonts.texts().1).to_owned(),
                    ),
                    self.install(state.fonts, Job::Fonts),
                ])
                .spacing(space_s),
                Job::Fonts(!state.fonts).terminal(),
            ));
        // Sterenn's own apps (a child's are the parents' to choose, the
        // trial session's Install apps has the lists only)
        let store = if crate::tools_account::child() || sterenn_apps::live::session() {
            store
        } else {
            store.add(
                settings::item_row(vec![
                    widget::container(crate::common::symbol("starred-symbolic", 24))
                        .center(Length::Fixed(32.0))
                        .into(),
                    label(
                        tr("Sterenn’s own apps"),
                        tr("Tonight’s sky and Capsule of the day.").to_owned(),
                    ),
                    widget::button::standard(tr("Choose…"))
                        .on_press(Message::Own(super::OwnMessage::Open))
                        .into(),
                ])
                .spacing(space_s),
            )
        };
        widget::column::with_capacity(2)
            .spacing(space_m)
            // The web apps among them, as in the first steps tour
            .push(apps::grid(apps::with_web_apps(
                tiles,
                web_apps,
                Some(Message::Open(Tool::WebApps)),
            )))
            .push(store)
            .into()
    }

    /// A category's apps by group, each with its checkbox, then Apply (its
    /// title and the way back are the page's, tools_view.rs)
    pub(super) fn list<'a>(&'a self, state: &'a State, n: usize) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let category = &CATEGORIES[n];
        // Its apps being installed: their boxes wait
        let idle = self.applying != Some(n);
        let installed = &state.installed[n];
        let rows = apps::checklist(
            category,
            &self.chosen[n],
            // What comes with Sterenn OS stays
            |i, tool| {
                idle && (state.brew || matches!(tool.kind, ToolKind::Flatpak(_)))
                    && !(apps::kept(tool) && installed.contains(&i))
            },
            move |i, on| Message::Tick(n, i, on),
        );
        let section = rows
            .into_iter()
            .fold(settings::section(), |section, row| section.add(row));
        let changed = self.chosen[n] != state.installed[n];
        let apply: Element<'a, Message> = if self.applying == Some(n) {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(20.0))
                .push(text::body(tr("Working…")))
                .into()
        } else {
            crate::common::admin_only(
                widget::button::suggested(tr("Apply"))
                    .on_press_maybe(
                        (changed && self.busy.is_none() && self.applying.is_none())
                            .then_some(Message::ListApply(n)),
                    )
                    .into(),
            )
        };
        let mut notes = Vec::new();
        if category
            .tools()
            .enumerate()
            .any(|(i, tool)| apps::kept(tool) && installed.contains(&i))
        {
            notes.push(tr(apps::KEPT_NOTE));
        }
        if n == DEVELOPMENT && !state.brew {
            notes.push(tr(apps::no_brew()));
        } else {
            notes.extend(apps::category_notes(n, state.nvidia.is_some()));
        }
        // What Apply will do, next to it
        let to_install: BTreeSet<usize> = self.chosen[n].difference(installed).copied().collect();
        let to_remove: BTreeSet<usize> = installed.difference(&self.chosen[n]).copied().collect();
        let mut changes = Vec::new();
        if !to_install.is_empty() {
            changes.push(fill(tr("To install: {}."), &category.names(&to_install)));
        }
        if !to_remove.is_empty() {
            changes.push(fill(tr("To remove: {}."), &category.names(&to_remove)));
        }
        // Another kind's apps being installed: Apply after them
        if changed && self.applying.is_some_and(|applying| applying != n) {
            changes.push(tr("Apply once the other apps are installed.").to_owned());
        }
        widget::column::with_capacity(3)
            .spacing(space_s)
            .push(section)
            .push(apps::notes(&notes))
            .push(
                widget::row::with_capacity(2)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(
                        crate::style::caption(changes.join(" "))
                            .wrapping(cosmic::iced::core::text::Wrapping::Word)
                            .width(Length::Fill),
                    )
                    .push(apply),
            )
            .into()
    }

    /// What the apps being installed say on Install apps' card and tile
    /// meanwhile: "Installing Krita…"
    pub(super) fn applying_caption(&self, state: &State) -> Option<String> {
        let n = self.applying?;
        let (chosen, installed) = (&self.chosen[n], &state.installed[n]);
        let new: BTreeSet<usize> = chosen.difference(installed).copied().collect();
        let old: BTreeSet<usize> = installed.difference(chosen).copied().collect();
        let category = &CATEGORIES[n];
        Some(match (new.is_empty(), old.is_empty()) {
            (false, true) => fill(tr("Installing {}…"), &category.names(&new)),
            (true, false) => fill(tr("Removing {}…"), &category.names(&old)),
            _ => tr("Installing and removing apps…").to_owned(),
        })
    }

    /// Install apps, its web apps' tile naming the sites added (tools_view.rs
    /// gives them: Web apps' page knows them)
    pub fn apps_page(&self, web_apps: &[String]) -> Element<'_, Message> {
        match &self.state {
            Some(state) => self.software(state, web_apps),
            None => widget::column::with_capacity(0).into(),
        }
    }

    /// Make it yours with the account's picture first (tools_view.rs gives
    /// it)
    pub fn look_page(&self, picture: Option<widget::image::Handle>) -> Element<'_, Message> {
        match &self.state {
            Some(state) => self.look(state, picture),
            None => widget::column::with_capacity(0).into(),
        }
    }

    /// The account's picture, the wallpaper, the size of the display, dark
    /// or light, the layout, the panel and dock (the rest of the look is in
    /// Settings, the menu's last entry)
    pub(super) fn look(
        &self,
        state: &State,
        picture: Option<widget::image::Handle>,
    ) -> Element<'_, Message> {
        let cosmic_theme::Spacing { space_s, .. } = theme::spacing();
        // Its own page, one level down (tools_picture.rs). The picture is
        // wider than the other rows' symbols: centered on them, its text in
        // line with theirs.
        let (title, _, caption) = Tool::Picture.texts();
        let side = crate::tools_account::LOOK_SIDE;
        let (picture, spacing) = match picture {
            Some(handle) => {
                let (picture, out) = crate::style::on_symbols(
                    widget::image(handle)
                        .width(Length::Fixed(f32::from(side)))
                        .height(Length::Fixed(f32::from(side))),
                    side,
                );
                (picture, space_s - out)
            }
            None => (state_icon("avatar-default-symbolic", false), space_s),
        };
        let picture = settings::item_row(vec![
            picture,
            label(tr(title), tr(caption).to_owned()),
            widget::button::standard(tr("Change…"))
                .on_press(Message::Open(Tool::Picture))
                .into(),
        ])
        .spacing(spacing);
        // The two layouts drawn small at the end of the row, as in the tour
        let layout = settings::item_row(vec![
            state_icon("panel-bottom-symbolic", false),
            label(tr("Layout"), String::new()),
            crate::style::layout_cards(
                state.bottom_bar,
                Message::Layout,
                crate::style::LAYOUT_CARD,
            ),
        ])
        .spacing(space_s);
        // Normal or Large (display_size.rs). On screens too small for
        // Large, the scale in Settings
        let display = match state.display {
            Some(large) => self.row(
                "video-display-symbolic",
                "Display",
                "The size of text, pointer and windows.",
                crate::style::choice([tr("Normal"), tr("Large")], large, Message::Display),
            ),
            None => self.row(
                "video-display-symbolic",
                "Screen scale",
                "Text and windows too small or too big?",
                widget::button::standard(tr("Settings"))
                    .on_press(Message::OpenSettings("displays"))
                    .into(),
            ),
        };
        // (the trial session has no account picture to choose)
        let look = if sterenn_apps::live::session() {
            settings::section()
        } else {
            settings::section().add(picture)
        };
        let mut look = look
            // (what a child wants to change first: Settings' own page, with
            // the Sterenn OS wallpapers and a photo of one's own)
            .add(
                self.row(
                    "preferences-desktop-wallpaper-symbolic",
                    "Wallpaper",
                    "A picture of Sterenn OS, or one of your photos.",
                    widget::button::standard(tr("Settings"))
                        .on_press(Message::OpenSettings("wallpaper"))
                        .into(),
                ),
            )
            .add(display)
            // Both choices shown, as in the tour (a switch left the light
            // theme to guess)
            .add(with_command(
                self.row(
                    "dark-mode-symbolic",
                    "Theme",
                    "",
                    crate::style::choices_owned(
                        vec![tr("Dark").to_owned(), tr("Light").to_owned()],
                        usize::from(!state.dark),
                        self.busy.is_none(),
                        |index| Message::Run(Job::Dark(index == 0)),
                    ),
                ),
                Job::Dark(!state.dark).terminal(),
            ))
            .add(layout);
        // The dock only exists with the panel at the top (the bar at the
        // bottom always stays visible)
        if !state.bottom_bar {
            look = look.add(switch_row(
                self.row(
                    "view-pin-symbolic",
                    "Panel and dock always visible",
                    "",
                    widget::toggler(state.bars_visible)
                        .on_toggle(Message::BarsVisible)
                        .into(),
                ),
                tr("Panel and dock always visible"),
                Some(Message::BarsVisible(!state.bars_visible)),
            ));
        }
        look.into()
    }

    /// The Sterenn OS look back, or every COSMIC setting
    pub(super) fn repair(&self) -> Element<'_, Message> {
        settings::section()
            .add(with_command(
                self.row(
                    "edit-undo-symbolic",
                    "The Sterenn OS look",
                    "Colors, theme, icons, fonts and wallpaper.",
                    self.button(Job::ResetTheme, "Restore", false),
                ),
                Job::ResetTheme.terminal(),
            ))
            .add(with_command(
                self.row(
                    "document-revert-symbolic",
                    "All desktop settings",
                    "Every setting back to its default. A copy is kept.",
                    self.button(Job::ResetConfig, "Reset", false),
                ),
                Job::ResetConfig.terminal(),
            ))
            .into()
    }
}

/// Print and scan: the printers added, or none yet, with the buttons to
/// Print Settings and Document Scanner (COSMIC Settings has no printer
/// page), then how it works
pub(super) fn printers_view<'a>(state: &State) -> Element<'a, Message> {
    let (title, caption) = if state.printers.is_empty() {
        (
            tr("No printer added yet.").trim_end_matches('.').to_owned(),
            tr("Most printers need no setup: turn yours on and print."),
        )
    } else {
        (
            state
                .printers
                .iter()
                .map(|printer| {
                    if printer.default {
                        fill(tr("{} (default)"), &printer.name)
                    } else {
                        printer.name.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(", "),
            if state.printers.len() == 1 {
                tr("Every app can print on it.")
            } else {
                tr("Every app can print on them.")
            },
        )
    };
    let mut buttons = widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .push(widget::button::standard(tr("Add or set up")).on_press(Message::OpenPrinters));
    if state.scanner {
        buttons = buttons.push(widget::button::standard(tr("Scan")).on_press(Message::OpenScanner));
    }
    with_steps(
        state_row(
            Standing::Plain("printer-symbolic"),
            title,
            caption.to_owned(),
            buttons.into(),
        ),
        crate::tool_steps::PRINT,
    )
}

/// The firmware's blue screens that ask for the driver's key, one picture
/// for each: they are in English on every computer (MokManager)
fn driver_key_steps(row: Element<'_, Message>) -> Element<'_, Message> {
    const SCREENS: [(&[u8], &str); 4] = [
        (include_bytes!("../res/driver-key-1.svg"), "Enroll MOK"),
        (include_bytes!("../res/driver-key-2.svg"), "Continue"),
        (include_bytes!("../res/driver-key-3.svg"), "Yes"),
        (include_bytes!("../res/driver-key-4.svg"), "sterennos"),
    ];
    let space_xxs = theme::spacing().space_xxs;
    let screens = (SCREENS.into_iter().enumerate())
        .map(|(i, (picture, choose))| {
            widget::column::with_capacity(2)
                .spacing(space_xxs)
                .push(
                    widget::svg(widget::svg::Handle::from_memory(picture))
                        .width(Length::Fill)
                        .content_fit(cosmic::iced::ContentFit::Contain),
                )
                .push(
                    widget::row::with_capacity(2)
                        .spacing(space_xxs)
                        .align_y(Alignment::Center)
                        .push(crate::tool_steps::number(i + 1))
                        .push(text::heading(choose)),
                )
                .width(Length::Fill)
                .into()
        })
        .collect();
    let line = |words| text::body(tr(words));
    widget::column::with_capacity(5)
        .spacing(theme::spacing().space_s)
        .push(settings::section().add(row))
        .push(text::heading(tr("On the blue screen")))
        .push(line("Each time: the down arrow, then Enter. For the password, type sterennos, then Enter: nothing shows as you type."))
        .push(crate::style::tile_grid(screens, 4))
        .push(line("The computer then offers to restart (Reboot): Enter. Take a photo of this page with your phone, it is not there during the restart."))
        .into()
}
