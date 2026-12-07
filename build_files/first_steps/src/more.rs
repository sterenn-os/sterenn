// The tools of Sterenn OS Tools that turn ujust commands into buttons:
// printing, what's inside, the battery, other disks, the look, the NVIDIA
// driver, fonts, apps, changing computers, repairs, and the tools for
// experienced users. Each button runs `ujust <recipe>` without a terminal
// (the recipes then skip their questions), so both do exactly the same.
//
// What cannot be undone in one click (a restart, a reset, the NVIDIA
// edition, a license) asks first, in a dialog. more_state.rs reads what the
// rows show, more_jobs.rs lists the changes the buttons make.

use crate::apps::{self, CATEGORIES, DEVELOPMENT, GAMES, PASSWORDS};
use crate::common::{
    Back, Standing, Summary, ToastAsk, fill, label, open_title, row_title, spawn, standing_icon,
    state_icon, switch_row, two_lines,
};
use crate::devtools::{self, ToolKind};
use crate::failure::{self, Failed, Outcome};
use crate::flatpaks;
use crate::hardware::Boot;
use crate::i18n::tr;
use cosmic::app::Task;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, cosmic_theme, theme};
use std::collections::BTreeSet;
use std::path::Path;
use std::process::{Command, Stdio};

#[path = "more_transfer.rs"]
mod transfer_view;
pub use transfer_view::TransferMessage;
#[path = "more_disks.rs"]
mod disks_view;
pub use disks_view::DisksMessage;
#[path = "more_name.rs"]
mod name_view;
pub use name_view::{NameMessage, TEXTS as NAME_TEXTS};
// What the rows show, read from the computer
#[path = "more_state.rs"]
mod state;
use state::{DriverKey, Present, State, read_state};
// Every change a button makes
#[path = "more_jobs.rs"]
mod jobs;
pub use jobs::Job;
// The tools' pages (Inside, Battery, NVIDIA, Advanced, Apps, Look, Repair)
#[path = "more_views.rs"]
mod views;

const UPDATES_HELPER: &str = "/usr/libexec/sterenn-updates-helper";
const TOOLS_HELPER: &str = "/usr/libexec/sterenn-tools-helper";
const FONTS_LICENSE: &str = "https://corefonts.sourceforge.net/eula.htm";
const VMS: &str = "org.virt_manager.virt-manager";
const SCANNER: &str = "org.gnome.SimpleScan";
/// Change computers: files to the other computer over Wi-Fi (a first-boot app)
const LOCALSEND: &str = "org.localsend.localsend_app";
/// COSMIC Store, for the apps outside Install apps' selection: its name (the
/// same in every language), its command and its icon
const STORE: &str = "COSMIC Store";
const STORE_COMMAND: &str = "cosmic-store";
const STORE_ICON: &str = "com.system76.CosmicStore";
const STORE_TITLE: &str = "Another app?";
const STORE_CAPTION: &str = "Thousands of other apps are in COSMIC Store.";

pub const TEXTS: &[&str] = &[
    // The Install apps tool
    apps::KEPT_NOTE,
    "To install: {}.",
    "To remove: {}.",
    STORE_TITLE,
    STORE_CAPTION,
    // Common
    "Install",
    "Remove",
    "Cancel",
    "Working…",
    // Computer
    "Settings",
    "Printers and scanners",
    "Most printers need nothing: turn yours on and print.",
    "They show in the print window of every app.",
    "{} (default)",
    "Add or set up",
    "Printers",
    "Scan",
    "Model",
    "Virtual machine ({})",
    "Unknown",
    "Processor and memory",
    "1 core",
    "{} cores",
    "{} GB of memory",
    "Graphics card",
    "{}. The open driver built into Linux works with it: nothing to install.",
    "Startup",
    "UEFI, Secure Boot on",
    "UEFI, Secure Boot off",
    "UEFI",
    "Legacy BIOS",
    "No battery on this computer: nothing to set.",
    "This computer starts in legacy BIOS mode. To open its settings, press the key shown when it powers on, often F2, F10 or Del.",
    "Battery charge limit",
    "Charging stops at 80 %: the battery lasts longer when the laptop stays plugged in.",
    "NVIDIA graphics card",
    "Use the NVIDIA edition of Sterenn OS, with NVIDIA’s own driver, for games and graphics apps.",
    "You use the NVIDIA edition, with NVIDIA’s own driver.",
    "Use it",
    "The NVIDIA edition is downloaded now and starts at the next restart. With Secure Boot on, a blue screen asks for the password sterennos once.",
    "Switch",
    "The NVIDIA edition starts at the next restart.",
    "Secure Boot does not let it load yet.",
    "Allow",
    "Allowed at the next restart",
    "Follow the steps below on the blue screen.",
    "Linux’s own driver works with this card.",
    "No NVIDIA graphics card in this computer: its open driver is already the right one.",
    "Storage",
    "{}, {} free",
    "Development tools",
    "Code editors, languages and containers, in Install apps.",
    "Firmware settings (BIOS/UEFI)",
    "Restart into the computer’s own settings: boot order, virtualization, Secure Boot…",
    "Restart",
    "The computer restarts now. Save your work first.",
    "Restart now",
    // Install apps
    "Microsoft fonts",
    "Arial, Times New Roman, Verdana… for documents made on Windows.",
    "Not installed",
    "Every app of your account can use them.",
    "Other fonts stand in for them: documents made on Windows can look different.",
    "Installed. Restart open apps to see them.",
    "Microsoft’s license applies to these fonts.",
    "Read it",
    "Accept and install",
    "Virtual machines",
    "virt-manager, to run Windows or another Linux in a window.",
    "FlatPark",
    "More apps in COSMIC Store, from outside Flathub. Less checked.",
    "Tick the ones you want, untick the ones to remove.",
    "Apply",
    // Appearance
    "Display",
    "Large: the text, the pointer and the windows get bigger at once.",
    "Normal",
    "Large",
    "Screen scale",
    "Text and windows too small or too big? Change the scale of the screen.",
    "Display settings",
    "Dark theme",
    "Light text on dark backgrounds. Off: the light theme.",
    "Light theme",
    "Undo",
    "Layout",
    "Panel and dock: like the Mac. One bar at the bottom: like Windows.",
    "Panel and dock",
    "Bar at the bottom",
    "Panel and dock always visible",
    "Off: they hide when a window covers them.",
    "The panel and dock hide when a window covers them.",
    "Open {}",
    "Document Scanner",
    "Change…",
    "More in Settings",
    "Accent color, wallpaper, panel, dock, fonts…",
    "Open",
    "The Sterenn OS look",
    "Back to the Sterenn OS colors, dark theme, icons, fonts and wallpaper. Panel, dock, keyboard and shortcuts stay.",
    "Restore",
    "All desktop settings",
    "Back to the Sterenn OS defaults, for every setting. A copy of the current ones is kept.",
    "Reset",
    "Every desktop setting goes back to the defaults. A copy is kept in your settings folder.",
    "Your colors, theme, fonts and wallpaper go back to the Sterenn OS ones.",
    "Log out and back in to finish.",
    "Save",
    "No printer added yet.",
    "Charging stops at 80 %.",
    "Off: charges to 100 %.",
    "None opens at startup yet.",
    "Its driver waits for your OK.",
    "Installed and in use.",
    "The open driver is in use.",
];

/// The parts of these pages, each one tool (tools.rs)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Print,
    Inside,
    Battery,
    Disks,
    Look,
    Nvidia,
    Fonts,
    Apps,
    Transfer,
    Repair,
    Advanced,
}

#[derive(Clone, Debug)]
pub enum Message {
    State(State),
    /// A button: asks first when the change needs it
    Ask(Job),
    Cancel,
    Run(Job),
    Done(Job, Outcome),
    /// A page of COSMIC Settings ("appearance", "displays")
    OpenSettings(&'static str),
    /// Display: Large (true) or Normal; then how it went
    Display(bool),
    DisplayDone(bool, Result<(), String>),
    /// Print Settings (system-config-printer): add or set up a printer
    OpenPrinters,
    /// Document Scanner
    OpenScanner,
    /// COSMIC Store: any app outside Install apps' selection
    OpenStore,
    /// One bar at the bottom (true), or the top bar and the dock
    Layout(bool),
    /// The top bar and the dock always visible (true), or hidden when a
    /// window covers them
    BarsVisible(bool),
    FontsLicense,
    /// Open a category's list of apps (a number of CATEGORIES), or go back
    /// to the tiles (None)
    ListOpen(Option<usize>),
    /// Another tool: the web apps tile, Make it yours' picture (the window
    /// opens it, tools.rs)
    Open(crate::tool_list::Tool),
    /// For experienced users' Development tools: Install apps, its list of
    /// developer tools open (the window does, tools.rs)
    DevTools,
    Tick(usize, usize, bool),
    ListApply(usize),
    ListDone(usize, Outcome),
    /// A program a button starts did not start
    Failed(Box<Failed<Message>>),
    /// A toast for the window to show (tools.rs); its button (Undo, Show)
    /// sends its message back here
    Toast(ToastAsk<Message>),
    /// Change computers (more_transfer.rs)
    Transfer(TransferMessage),
    /// Other disks (more_disks.rs)
    Disks(DisksMessage),
    /// The computer's name (more_name.rs)
    Name(NameMessage),
}

pub struct Page {
    state: Option<State>,
    /// The tiles to show until the state is read
    present: Present,
    busy: Option<Job>,
    asking: Option<Job>,
    /// The category whose list is shown in place of the tiles, the apps
    /// ticked in each list, the list being applied
    open: Option<usize>,
    /// A list to open once the state is read (screenshot test)
    preview_list: Option<usize>,
    chosen: Vec<BTreeSet<usize>>,
    applying: Option<usize>,
    /// What did not work, until the window takes it for its dialog
    /// (tools.rs)
    failed: Option<Failed<Message>>,
    /// Change computers: the settings file being saved, the dialog that
    /// takes one back and the file it shows
    saving: bool,
    restore: Option<transfer_view::Step>,
    restored: Option<(crate::transfer::Restore, BTreeSet<crate::transfer::Group>)>,
    /// Other disks: the switches and what Apply said
    disks: disks_view::DisksView,
    /// The computer's name: its field while it is open
    name: name_view::NameView,
}

/// Print and scan: the printers added, or none yet, with the buttons to
/// Print Settings and Document Scanner (COSMIC Settings has no printer
/// page); then how it works
fn printers_view<'a>(state: &State) -> Element<'a, Message> {
    let (title, caption) = if state.printers.is_empty() {
        (
            tr("No printer added yet.").trim_end_matches('.').to_owned(),
            tr("Most printers need nothing: turn yours on and print."),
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
            tr("They show in the print window of every app."),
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

/// A tool's first row, which says where things stand: its symbol (a green
/// tick, the warning sign, or its own), its title, its caption, its button
fn state_row<'a>(
    standing: Standing,
    title: String,
    caption: String,
    control: Element<'a, Message>,
) -> Element<'a, Message> {
    settings::item_row(vec![
        standing_icon(standing),
        two_lines(row_title(title).into(), caption),
        control,
    ])
    .spacing(theme::spacing().space_s)
    .into()
}

/// A tool's only row in its section, then how the tool works
fn with_steps<'a>(
    row: Element<'a, Message>,
    steps: crate::tool_steps::Steps,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(theme::spacing().space_s)
        .push(settings::section().add(row))
        .push(crate::tool_steps::view(steps))
        .into()
}

/// A row that only tells: its symbol, its title, what was found
fn info_row<'a>(icon: &'static str, title: &'static str, value: String) -> Element<'a, Message> {
    settings::item_row(vec![state_icon(icon, false), label(tr(title), value)])
        .spacing(theme::spacing().space_s)
        .into()
}

fn refresh() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(read_state)
                .await
                .unwrap_or_default()
        },
        |state| cosmic::Action::App(Message::State(state)),
    )
}

impl Page {
    pub fn new() -> (Self, Task<Message>) {
        let page = Page {
            state: None,
            present: Present::read(),
            busy: None,
            asking: None,
            open: None,
            chosen: vec![BTreeSet::new(); CATEGORIES.len()],
            applying: None,
            failed: None,
            preview_list: if crate::common::preview("games") {
                Some(GAMES)
            } else {
                crate::common::preview("developer-tools").then_some(DEVELOPMENT)
            },
            saving: false,
            restore: None,
            restored: None,
            disks: Default::default(),
            // The field open with a name typed (screenshot test)
            name: if crate::common::preview("rename") {
                name_view::NameView::preview("Léa's laptop")
            } else {
                Default::default()
            },
        };
        // `sterenn-tools --restore` (the tour's "Bring your things"):
        // the file chooser at once
        let restore = if std::env::args().any(|arg| arg == "--restore") {
            Task::done(cosmic::Action::App(Message::Transfer(
                TransferMessage::Open,
            )))
        } else {
            Task::none()
        };
        (page, Task::batch([refresh(), restore]))
    }

    /// A change of the desktop's look, said with a button to take it back
    fn undo_toast(&mut self, message: &'static str, undo: Message) -> Task<Message> {
        crate::common::toast(
            tr(message).to_owned(),
            Some((tr("Undo").to_owned(), undo)),
            Message::Toast,
        )
    }

    fn toast(&mut self, message: &'static str) -> Task<Message> {
        crate::common::toast(tr(message).to_owned(), None, Message::Toast)
    }

    /// Starts a program for a button: a card when it does not start
    fn launch(
        &self,
        program: &str,
        args: &[&str],
        title: impl Into<String>,
        retry: Message,
    ) -> Task<Message> {
        failure::launch(program, args, title, retry, Message::Failed)
    }

    /// What did not work, for the window's dialog (tools.rs)
    pub fn take_failed(&mut self) -> Option<Failed<Message>> {
        self.failed.take()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::State(state) => {
                self.disks_reread(&state.disks);
                self.state = Some(state);
                if let Some(list) = self.preview_list.take() {
                    let open = self.update(Message::ListOpen(Some(list)));
                    // The guide's picture of Games: Steam and Heroic just
                    // ticked, Apply ready
                    if list == GAMES {
                        let picked = CATEGORIES[GAMES]
                            .tools()
                            .enumerate()
                            .filter(|(_, tool)| matches!(tool.name, "Steam" | "Heroic"))
                            .map(|(i, _)| i);
                        self.chosen[GAMES].extend(picked);
                    }
                    return open;
                }
            }
            Message::Ask(job) => {
                if job.question().is_some() {
                    self.asking = Some(job);
                } else {
                    return self.update(Message::Run(job));
                }
            }
            Message::Cancel => self.asking = None,
            Message::Run(job) => {
                self.asking = None;
                self.busy = Some(job);
                // The switch and the theme show the change at once
                if let (Job::Dark(on), Some(state)) = (job, self.state.as_mut()) {
                    state.dark = on;
                }
                let (program, args) = job.command();
                let args = args.into_iter().map(str::to_owned).collect();
                return Task::perform(failure::run(program, args, None), move |result| {
                    cosmic::Action::App(Message::Done(job, result))
                });
            }
            Message::Done(job, result) => {
                self.busy = None;
                let toast = match result {
                    None => Task::none(),
                    Some(Err(failure)) => {
                        self.failed =
                            Some(Failed::new(tr(job.title()), failure, Message::Run(job)));
                        Task::none()
                    }
                    Some(Ok(())) => match (job, job.done()) {
                        (Job::Dark(on), _) => self.undo_toast(
                            if on { "Dark theme" } else { "Light theme" },
                            Message::Run(Job::Dark(!on)),
                        ),
                        (_, Some(text)) => self.toast(text),
                        (_, None) => Task::none(),
                    },
                };
                return Task::batch([toast, refresh()]);
            }
            Message::OpenSettings(page) => {
                return self.launch(
                    "cosmic-settings",
                    &[page],
                    open_title(tr("Settings")),
                    Message::OpenSettings(page),
                );
            }
            Message::Display(large) => {
                return Task::perform(
                    tokio::task::spawn_blocking(move || crate::display_size::set(large)),
                    move |result| {
                        let result = result.unwrap_or_else(|error| Err(error.to_string()));
                        cosmic::Action::App(Message::DisplayDone(large, result))
                    },
                );
            }
            Message::DisplayDone(large, Ok(())) => {
                if let Some(state) = &mut self.state {
                    state.display = Some(large);
                }
            }
            Message::DisplayDone(large, Err(error)) => {
                self.failed = Some(Failed::new(
                    tr("Display"),
                    failure::local(&error),
                    Message::Display(large),
                ));
            }
            Message::OpenPrinters => {
                return self.launch(
                    "system-config-printer",
                    &[],
                    open_title(tr("Printers")),
                    Message::OpenPrinters,
                );
            }
            Message::OpenScanner => {
                return self.launch(
                    "flatpak",
                    &["run", SCANNER],
                    open_title(tr("Document Scanner")),
                    Message::OpenScanner,
                );
            }
            Message::OpenStore => {
                return self.launch(STORE_COMMAND, &[], open_title(STORE), Message::OpenStore);
            }
            Message::Layout(bottom) => {
                let name = if bottom {
                    "Bar at the bottom"
                } else {
                    "Panel and dock"
                };
                if let Err(error) = crate::layout::set_bottom_bar(bottom) {
                    self.failed = Some(Failed::new(
                        tr(name),
                        failure::local(&error),
                        Message::Layout(bottom),
                    ));
                    return Task::none();
                }
                if let Some(state) = &mut self.state {
                    state.bottom_bar = bottom;
                }
                return self.undo_toast(name, Message::Layout(!bottom));
            }
            Message::BarsVisible(visible) => {
                if let Err(error) = crate::layout::set_bars_always_visible(visible) {
                    self.failed = Some(Failed::new(
                        tr("Panel and dock always visible"),
                        failure::local(&error),
                        Message::BarsVisible(visible),
                    ));
                    return Task::none();
                }
                if let Some(state) = &mut self.state {
                    state.bars_visible = visible;
                }
                return self.undo_toast(
                    if visible {
                        "Panel and dock always visible"
                    } else {
                        "The panel and dock hide when a window covers them."
                    },
                    Message::BarsVisible(!visible),
                );
            }
            // The window shows them (tools.rs)
            Message::Toast(_) | Message::Open(_) | Message::DevTools => {}
            Message::Failed(failed) => self.failed = Some(*failed),
            Message::FontsLicense => {
                return self.launch(
                    "xdg-open",
                    &[FONTS_LICENSE],
                    tr("Microsoft fonts"),
                    Message::FontsLicense,
                );
            }
            Message::ListOpen(open) => {
                self.open = open;
                // Ticked: what is installed, nothing more
                if let (Some(n), Some(state)) = (open, &self.state) {
                    self.chosen[n] = state.installed[n].clone();
                }
            }
            Message::Tick(list, i, on) => {
                let chosen = &mut self.chosen[list];
                if on {
                    chosen.insert(i);
                } else {
                    chosen.remove(&i);
                }
            }
            Message::ListApply(list) => {
                let Some(state) = &self.state else {
                    return Task::none();
                };
                let n = list;
                self.applying = Some(list);
                return Task::perform(
                    apply_list(list, state.installed[n].clone(), self.chosen[n].clone()),
                    move |result| cosmic::Action::App(Message::ListDone(list, result)),
                );
            }
            Message::ListDone(list, result) => {
                self.applying = None;
                let toast = match result {
                    None => Task::none(),
                    Some(Err(failure)) => {
                        self.failed = Some(Failed::new(
                            tr(CATEGORIES[list].title),
                            failure,
                            Message::ListApply(list),
                        ));
                        Task::none()
                    }
                    Some(Ok(())) => {
                        let n = list;
                        self.open = None;
                        // Bitwarden just installed: its Firefox extension
                        // too (devtools.rs)
                        if list == PASSWORDS
                            && let Some(state) = &self.state
                        {
                            let bitwarden = CATEGORIES[n].tools().position(|tool| {
                                tool.kind == ToolKind::Flatpak(devtools::BITWARDEN)
                            });
                            if bitwarden.is_some_and(|i| {
                                self.chosen[n].contains(&i) && !state.installed[n].contains(&i)
                            }) {
                                let command = devtools::BITWARDEN_EXTENSION;
                                spawn(command[0], &command[1..]);
                            }
                        }
                        self.toast(CATEGORIES[n].done)
                    }
                };
                return Task::batch([toast, refresh()]);
            }
            Message::Transfer(message) => return self.transfer_update(message),
            Message::Disks(message) => return self.disks_update(message),
            Message::Name(message) => return self.name_update(message),
        }
        Task::none()
    }

    /// The button of a row: a spinner while its change runs, else the
    /// button (disabled while another change runs)
    fn button<'a>(&self, job: Job, name: &'static str, suggested: bool) -> Element<'a, Message> {
        if self.busy == Some(job) {
            return widget::row::with_capacity(2)
                .spacing(theme::spacing().space_xxs)
                .align_y(Alignment::Center)
                .push(widget::progress_bar::indeterminate_circular().size(20.0))
                .push(text::body(tr("Working…")))
                .into();
        }
        let message = self.busy.is_none().then_some(Message::Ask(job));
        let button = if suggested {
            widget::button::suggested(tr(name))
        } else {
            widget::button::standard(tr(name))
        }
        .on_press_maybe(message)
        .into();
        if job.asks_admin() {
            crate::common::admin_only(button)
        } else {
            button
        }
    }

    /// Install or Remove, after what is there
    fn install<'a>(&self, installed: bool, job: fn(bool) -> Job) -> Element<'a, Message> {
        if installed {
            self.button(job(false), "Remove", false)
        } else {
            self.button(job(true), "Install", false)
        }
    }

    fn toggler<'a>(&self, on: bool, job: fn(bool) -> Job) -> Element<'a, Message> {
        let toggler = widget::toggler(on);
        if self.busy.is_none() {
            toggler.on_toggle(move |on| Message::Run(job(on))).into()
        } else {
            toggler.into()
        }
    }

    /// A row with a switch for `job`, which the keyboard reaches too
    /// (common::switch_row)
    fn switch<'a>(
        &self,
        icon: &'static str,
        title: &'static str,
        caption: &'static str,
        on: bool,
        job: fn(bool) -> Job,
    ) -> Element<'a, Message> {
        switch_row(
            self.row(icon, title, caption, self.toggler(on, job)),
            tr(title),
            self.flip(on, job),
        )
    }

    /// What flipping a switch for `job` sends (None while a change runs)
    fn flip(&self, on: bool, job: fn(bool) -> Job) -> Option<Message> {
        self.busy.is_none().then(|| Message::Run(job(!on)))
    }

    /// A row: its symbol, its text, its button. While its change waits for
    /// an answer, the question and Cancel / confirm under it
    fn row<'a>(
        &self,
        icon: &'static str,
        title: &'static str,
        caption: &'static str,
        control: Element<'a, Message>,
    ) -> Element<'a, Message> {
        settings::item_row(vec![
            state_icon(icon, false),
            label(tr(title), tr(caption).to_owned()),
            control,
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// A change that cannot be undone in one click asks first, in a dialog
    /// over the window, named after its row (a question under the row
    /// pushed the rows after it down)
    fn question(&self) -> Option<Element<'_, Message>> {
        let job = self.asking?;
        let confirm = if matches!(job, Job::ResetConfig | Job::ResetTheme) {
            // Settings lost: the warning style
            widget::button::destructive(tr(job.confirm()))
        } else {
            widget::button::suggested(tr(job.confirm()))
        };
        let mut dialog = widget::dialog()
            .title(tr(job.title()))
            .body(tr(job.question()?))
            .primary_action(confirm.on_press(Message::Run(job)))
            .secondary_action(widget::button::standard(tr("Cancel")).on_press(Message::Cancel));
        if job == Job::Fonts(true) {
            dialog = dialog.tertiary_action(
                widget::button::link(tr("Read it"))
                    .trailing_icon(true)
                    .on_press(Message::FontsLicense),
            );
        }
        Some(dialog.into())
    }

    /// The dialog over the window, if any: a question before a change, or
    /// Change computers taking a settings file back
    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        self.question().or_else(|| self.restore_dialog())
    }

    /// The kind of apps whose list is open in Install apps, and whether it
    /// can be left (not while its apps are installed)
    pub fn open_list(&self) -> Option<(usize, bool)> {
        self.open.map(|n| (n, self.applying.is_none()))
    }

    /// What Escape or the back button does first on one of these tools
    /// (tools_view.rs): takes the question back, closes the settings file
    /// being taken back, the name's field, the list of apps open; waits
    /// while one of them is at work; else goes back to the toolbox
    pub fn back(&self, part: Option<Part>) -> Back<Message> {
        if self.asking.is_some() {
            return Back::Page(Message::Cancel);
        }
        match &self.restore {
            Some(transfer_view::Step::Working) => return Back::Wait,
            Some(_) => return Back::Page(Message::Transfer(TransferMessage::Close)),
            None => {}
        }
        match part {
            Some(Part::Inside) if self.name.is_open() => {
                if self.name.is_saving() {
                    Back::Wait
                } else {
                    Back::Page(Message::Name(NameMessage::Cancel))
                }
            }
            Some(Part::Apps) if self.open.is_some() => {
                if self.applying.is_some() {
                    Back::Wait
                } else {
                    Back::Page(Message::ListOpen(None))
                }
            }
            _ => Back::Leave,
        }
    }

    /// One tool (tools.rs gives it its title and frame)
    pub fn view(&self, part: Part) -> Element<'_, Message> {
        let cosmic_theme::Spacing { space_s, .. } = theme::spacing();
        let content = widget::column::with_capacity(3)
            .spacing(space_s)
            .align_x(Alignment::Center);
        let Some(state) = &self.state else {
            return content.into();
        };
        content
            .push(match part {
                Part::Print => printers_view(state),
                Part::Inside => self.inside(state),
                Part::Battery => self.battery(state),
                Part::Disks => self.disks_list(&state.disks),
                Part::Look => self.look(state, None),
                Part::Nvidia => self.nvidia(state),
                Part::Fonts => self.fonts(state),
                Part::Apps => self.software(state),
                Part::Transfer => self.transfer(state),
                Part::Repair => self.repair(),
                Part::Advanced => self.advanced(state),
            })
            .into()
    }

    /// What the toolbox's tile says about a tool (tools.rs)
    pub fn summary(&self, part: Part) -> Summary {
        let Some(state) = &self.state else {
            let present = match part {
                Part::Battery => self.present.battery,
                Part::Disks => self.present.disks,
                Part::Nvidia => self.present.nvidia,
                _ => true,
            };
            return if present {
                Summary::Unknown
            } else {
                Summary::Hidden
            };
        };
        match part {
            Part::Print => match state.printers.iter().find(|printer| printer.default) {
                _ if state.printers.is_empty() => {
                    Summary::Says(tr("No printer added yet.").to_owned())
                }
                Some(printer) => Summary::Says(printer.name.clone()),
                None => Summary::Says(state.printers[0].name.clone()),
            },
            Part::Inside => {
                let hw = crate::hardware::hardware();
                let model = match (&hw.virtual_machine, hw.model.is_empty()) {
                    (Some(hypervisor), _) => fill(tr("Virtual machine ({})"), hypervisor),
                    (None, false) => hw.model.clone(),
                    (None, true) => tr("Unknown").to_owned(),
                };
                // The model, then its memory, short ("Lenovo IdeaPad Slim
                // 5, 16 GB"); the model alone when both would not fit on
                // the tile (its memory is on the page)
                let memory = fill(tr("{} GB"), &hw.memory_gb.to_string());
                if hw.memory_gb > 0 && model.chars().count() + memory.chars().count() <= 30 {
                    Summary::Says(format!("{model}, {memory}"))
                } else {
                    Summary::Says(model)
                }
            }
            Part::Battery => match state.battery_limit {
                None => Summary::Hidden,
                Some(true) => Summary::Says(tr("Charging stops at 80 %.").to_owned()),
                Some(false) => Summary::Says(tr("Off: charges to 100 %.").to_owned()),
            },
            Part::Disks => {
                if state.disks.is_empty() {
                    Summary::Hidden
                } else if state.disks.iter().any(crate::disks::Disk::problem) {
                    Summary::Warns(crate::disks::summary(&state.disks))
                } else if state.disks.iter().any(crate::disks::Disk::at_startup) {
                    Summary::Says(crate::disks::summary(&state.disks))
                } else {
                    Summary::Says(tr("None opens at startup yet.").to_owned())
                }
            }
            Part::Look => Summary::Says(
                tr(if state.dark {
                    "Dark theme"
                } else {
                    "Light theme"
                })
                .to_owned(),
            ),
            Part::Nvidia => match (state.nvidia, state.driver_key) {
                (None, _) => Summary::Hidden,
                (Some(true), Some(DriverKey::Missing)) => {
                    Summary::Warns(tr("Its driver waits for your OK.").to_owned())
                }
                (Some(true), _) => Summary::Says(tr("Installed and in use.").to_owned()),
                (Some(false), _) => Summary::Says(tr("The open driver is in use.").to_owned()),
            },
            Part::Fonts => Summary::Says(
                tr(if state.fonts {
                    "Installed."
                } else {
                    "Arial, Times New Roman, Verdana…"
                })
                .to_owned(),
            ),
            Part::Apps => Summary::Says(tr("The best known, by need").to_owned()),
            Part::Transfer => Summary::Says(tr("Settings, apps and files").to_owned()),
            Part::Repair | Part::Advanced => Summary::Unknown,
        }
    }

    /// Whether the state was read (the toolbox's line waits for it)
    pub fn is_read(&self) -> bool {
        self.state.is_some()
    }

    /// The tool opened (tools.rs): lists show what is installed now, the
    /// name its Rename button
    pub fn opened(&mut self, part: Part) -> Task<Message> {
        match part {
            Part::Disks => self.update(Message::Disks(DisksMessage::Open)),
            Part::Apps => self.update(Message::ListOpen(None)),
            Part::Inside => self.update(Message::Name(NameMessage::Cancel)),
            _ => Task::none(),
        }
    }
}

/// Installs the apps ticked and removes the ones unticked, as the first
/// steps tour installs developer tools (devtools.rs): Homebrew for the user,
/// Flatpak for everyone (flatpaks.rs). None: the password prompt was
/// dismissed; the last failure otherwise
pub(crate) async fn apply_list(
    list: usize,
    installed: BTreeSet<usize>,
    chosen: BTreeSet<usize>,
) -> Outcome {
    let (mut formulas, mut casks, mut apps) = (Vec::new(), Vec::new(), Vec::new());
    let (mut old_formulas, mut old_casks, mut old_apps) = (Vec::new(), Vec::new(), Vec::new());
    for (i, tool) in CATEGORIES[list].tools().enumerate() {
        let add = chosen.contains(&i) && !installed.contains(&i);
        // (what comes with Sterenn OS stays: its box cannot be unticked)
        let remove = !chosen.contains(&i) && installed.contains(&i) && !apps::kept(tool);
        if !add && !remove {
            continue;
        }
        match tool.kind {
            ToolKind::Formula(names) if add => formulas.extend(names),
            ToolKind::Formula(names) => old_formulas.push(names[0]),
            ToolKind::Cask(name, tap) if add => casks.push(devtools::cask_name(name, tap)),
            ToolKind::Cask(name, tap) => old_casks.push(devtools::cask_name(name, tap)),
            ToolKind::Flatpak(app) if add => apps.push(app.to_owned()),
            ToolKind::Flatpak(app) => old_apps.push(app.to_owned()),
        }
    }
    let mut result = Ok(());
    if (!formulas.is_empty() || !casks.is_empty())
        && let Err(error) = devtools::brew_install(formulas, casks).await
    {
        result = Err(failure::failure(&error));
    }
    if (!old_formulas.is_empty() || !old_casks.is_empty())
        && let Err(error) = devtools::brew_remove(old_formulas, old_casks).await
    {
        result = Err(failure::failure(&error));
    }
    match flatpaks::install(apps).await {
        Some(Ok(())) => {}
        Some(Err(failure)) => result = Err(failure),
        None => return None,
    }
    match flatpaks::uninstall(old_apps).await {
        Some(Ok(())) => {}
        Some(Err(failure)) => result = Err(failure),
        None => return None,
    }
    Some(result)
}
