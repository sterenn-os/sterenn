// Control Center, Get help: an AI assistant that runs on this computer,
// for experienced users (technical details shown), never on a child's
// account. Goose asks a model served on this computer (llmman), and reads
// how the computer is doing through read-only tools: it changes nothing.
// No model is imposed: the person picks one, each saying what it downloads
// and the memory it needs. A star marks the one that suits the computer's
// memory and graphics card. /usr/libexec/sterenn-ai-assistant sets it all
// up in the account, as a user unit that goes on if the window closes.
// This page reads its progress from the state file it writes.

use crate::common::{Standing, fill, label, row_title, standing_icon, state_icon};
use crate::i18n::tr;
use crate::units::size;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, theme};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};
use sterenn_apps::host;

pub const ASSISTANT: &str = "/usr/libexec/sterenn-ai-assistant";
/// `open` first waits for the model server, for 60 tries of up to 3 seconds
pub const OPEN_WATCH: Duration = Duration::from_secs(190);
/// A setup that wrote nothing by then did not start
const STARTS_WITHIN: Duration = Duration::from_secs(30);

/// A model to pick: its name, its maker, its reference for llmman (Docker
/// Hub's ai/ models, 4-bit, by digest: what was tried is what downloads),
/// its license, what it downloads, the memory a computer needs to run it beside the desktop and a browser, the billions of
/// parameters it uses for each word (fewer than its size for a mixture of
/// experts), and the graphics card memory that holds it whole
pub struct Model {
    pub name: &'static str,
    pub maker: &'static str,
    pub reference: &'static str,
    pub licence: &'static str,
    pub download: u64,
    pub memory_gb: u64,
    pub active: u8,
    pub card_gb: u64,
}

/// Open models, from the smallest computers up
pub const MODELS: &[Model] = &[
    Model {
        name: "Qwen3.5 9B",
        maker: "Alibaba",
        reference: "qwen3.5:9b-q4_K_M@sha256:3493c33b5d9cffd4abedb10f22578831443197ff2aaa10924d8ac1ad345a232b",
        licence: "Apache 2.0",
        download: 6_600_000_000,
        memory_gb: 16,
        active: 9,
        card_gb: 8,
    },
    Model {
        name: "Granite 4.2 8B",
        maker: "IBM",
        reference: "granite4.2:8b-q4_K_M@sha256:43ac463eae5e6261ee2c22554f93de92fe0a90d77c0255cec92e2146ea627da2",
        licence: "Apache 2.0",
        download: 5_350_000_000,
        memory_gb: 16,
        active: 8,
        card_gb: 8,
    },
    Model {
        name: "Ministral 3 14B",
        maker: "Mistral AI",
        reference: "ministral-3:14b-instruct-q4_K_M@sha256:d819f593847b755636bdea5383ef5488034ebeb5207024e5ab4242580e6b40aa",
        licence: "Apache 2.0",
        download: 9_120_000_000,
        memory_gb: 24,
        active: 14,
        card_gb: 12,
    },
    Model {
        name: "Qwen3.6 35B-A3B",
        maker: "Alibaba",
        reference: "qwen3.6:35b-a3b-q4_K_M@sha256:1671a5da75acd93e8ab3da07267d2d6819baea1eedade84f4d5c13cb595ce607",
        licence: "Apache 2.0",
        download: 23_030_000_000,
        memory_gb: 32,
        active: 3,
        card_gb: 24,
    },
];

pub const TEXTS: &[&str] = &[
    "AI assistant",
    "An AI on this computer. Nothing you type leaves it.",
    "Set up…",
    "Change…",
    "Ready, with {}. Nothing you type leaves this computer.",
    "It changes nothing. Its answers can be wrong.",
    "Choose its model",
    "{} to download, for {} GB of memory. By {}, {} license.",
    "Needs {} GB of memory: this computer has {} GB.",
    "Slow here: quick with a {} GB graphics card.",
    "Recommended for this computer’s memory ({} GB) and graphics card ({} GB).",
    "Recommended for this computer’s memory ({} GB). Its graphics card does not speed up AI.",
    "To download: {} ({}) and the assistant.",
    "To download: {} ({}).",
    "In use. Pick another model to change.",
    "Show",
    "Pick a model.",
    "Installing the assistant",
    "Goose, llmman and the read-only tools, with Homebrew.",
    "Downloading {}",
    "{} of {}",
    "Starting {}",
    "The first start fetches the engine that suits this computer.",
    "Ready, with {}",
    "Goose asks it, on this computer only.",
    "Removing the assistant",
    "The setup did not finish",
    "Homebrew is not set up yet.",
    "Goose runs on x86_64 computers only.",
    "Homebrew could not install the assistant’s tools. Check the connection, then try again.",
    "The model server did not start. Restart the computer, then try again.",
    "The download did not finish. Check the connection, then try again.",
    "The model did not start: this computer may not have the memory it needs.",
    "The setup stopped before the end.",
    "Remove the AI assistant?",
    "Its tools and its model ({}) are deleted from this computer. You can set it up again later: the model then downloads again.",
    "Remove",
    "Cancel",
];

/// What the setup is doing, from its state file
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Status {
    /// Never set up, or removed
    #[default]
    None,
    Installing(String),
    Downloading {
        model: String,
        done: u64,
        total: u64,
    },
    Starting(String),
    Ready(String),
    Failed {
        model: String,
        error: String,
    },
    /// Remove is at work (this window's)
    Removing,
}

impl Status {
    fn working(&self) -> bool {
        matches!(
            self,
            Status::Installing(_) | Status::Downloading { .. } | Status::Starting(_)
        )
    }

    /// The model in use, once set up
    fn ready(&self) -> Option<&str> {
        match self {
            Status::Ready(model) => Some(model),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Open,
    Close,
    Pick(usize),
    Install,
    /// Goose, in the assistant's profile
    Launch,
    /// Remove: asks first
    AskRemove,
    KeepIt,
    Remove,
    /// What was asked is over, or did not start: where it stands
    Over,
    /// The state file again (every second while a setup runs)
    Read,
}

/// What the page asks of Get help (help.rs), which starts it and shows its
/// card when it does not work
pub enum Run {
    Setup(&'static str),
    Goose,
    Remove,
}

#[derive(Default)]
pub struct Ai {
    /// This computer can have it, and the account is not a child's
    allowed: bool,
    open: bool,
    chosen: Option<usize>,
    status: Status,
    /// Remove's question is open
    asking: bool,
    /// How fast the model downloads, for the time left
    pace: Option<crate::common::Pace>,
    /// When a setup was asked for, and the state file's date then
    asked: Option<(Instant, Option<SystemTime>)>,
}

fn state_file() -> PathBuf {
    crate::system::xdg("XDG_STATE_HOME", ".local/state").join("sterenn-ai/state")
}

fn written() -> Option<SystemTime> {
    std::fs::metadata(state_file()).ok()?.modified().ok()
}

/// The state file's lines (key=value): a setup whose process is gone
/// stopped before the end (a restart, the session closed)
fn parse(state: &str, running: impl Fn(&str) -> bool) -> Status {
    let value = |key: &str| {
        state
            .lines()
            .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
            .unwrap_or_default()
            .to_owned()
    };
    let model = value("model");
    let number = |key: &str| value(key).parse().unwrap_or(0);
    let step = value("step");
    if matches!(step.as_str(), "tools" | "model" | "engine") && !running(&value("pid")) {
        return Status::Failed {
            model,
            error: "stopped".into(),
        };
    }
    match step.as_str() {
        "tools" => Status::Installing(model),
        "model" => Status::Downloading {
            model,
            done: number("done"),
            total: number("total"),
        },
        "engine" => Status::Starting(model),
        "ready" => Status::Ready(model),
        "failed" => Status::Failed {
            model,
            error: value("error"),
        },
        _ => Status::None,
    }
}

fn read() -> Status {
    std::fs::read_to_string(state_file())
        .map(|state| {
            parse(&state, |pid| {
                !pid.is_empty() && Path::new("/proc").join(pid).exists()
            })
        })
        .unwrap_or_default()
}

/// Whether a model runs on a computer with this memory (a 16 GB computer
/// reports a little less)
fn fits(model: &Model, memory_gb: u64) -> bool {
    memory_gb + 1 >= model.memory_gb
}

/// What runs a model here: the computer's memory, and the memory of a
/// graphics card the model's engine can use (None: the processor works)
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Machine {
    pub memory_gb: u64,
    pub card_gb: Option<u64>,
}

impl Machine {
    pub fn this() -> Self {
        Machine {
            memory_gb: crate::hardware::hardware().memory_gb,
            card_gb: card_memory(),
        }
    }
}

/// Up to this many billion parameters for each word, a recent processor
/// answers at a reading pace. A bigger model wants a graphics card
const QUICK_ON_PROCESSOR: u8 = 9;

/// Whether a model answers quickly here: whole on the graphics card, or
/// light enough for the processor
fn quick(model: &Model, machine: Machine) -> bool {
    model.active <= QUICK_ON_PROCESSOR || machine.card_gb.is_some_and(|card| card >= model.card_gb)
}

/// The biggest model that fits and answers quickly here, the first of its
/// size
pub fn recommended(machine: Machine) -> Option<usize> {
    let good = |model: &Model| fits(model, machine.memory_gb) && quick(model, machine);
    let best = MODELS
        .iter()
        .filter(|model| good(model))
        .map(|model| model.memory_gb)
        .max()?;
    MODELS
        .iter()
        .position(|model| model.memory_gb == best && good(model))
}

/// The memory of a graphics card the model's engine can use, in GB: an
/// NVIDIA card with NVIDIA's driver, or an AMD card with 4 GB or more of
/// its own. Intel's share the computer's memory, as small AMD shares do:
/// there the processor does as well. Read once.
fn card_memory() -> Option<u64> {
    static CARD: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    *CARD.get_or_init(|| nvidia_memory().max(amd_memory()))
}

fn nvidia_memory() -> Option<u64> {
    if !host::file("/sys/module/nvidia").exists() {
        return None;
    }
    let output = host::program("nvidia-smi")
        .args(["--query-gpu=memory.total", "--format=csv,noheader,nounits"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    nvidia_gb(&String::from_utf8_lossy(&output.stdout))
}

/// nvidia-smi's memory of each card, in MiB, one per line: the biggest,
/// in GB
fn nvidia_gb(output: &str) -> Option<u64> {
    output
        .lines()
        .filter_map(|line| line.trim().parse::<u64>().ok())
        .max()
        .map(|mib| gb(mib << 20))
}

fn amd_memory() -> Option<u64> {
    let cards = std::fs::read_dir(host::file("/sys/class/drm")).ok()?;
    let sizes: Vec<u64> = cards
        .flatten()
        .map(|entry| entry.path().join("device"))
        .filter(|device| {
            std::fs::read_to_string(device.join("vendor")).is_ok_and(|id| id.trim() == "0x1002")
        })
        .filter_map(|device| std::fs::read_to_string(device.join("mem_info_vram_total")).ok())
        .filter_map(|bytes| bytes.trim().parse().ok())
        .collect();
    amd_gb(&sizes)
}

/// The biggest AMD card's own memory, in GB, when it is a graphics card's
/// (4 GB or more), not a small share of the computer's
fn amd_gb(sizes: &[u64]) -> Option<u64> {
    sizes
        .iter()
        .map(|&bytes| gb(bytes))
        .max()
        .filter(|&card| card >= 4)
}

/// Bytes in GB (GiB, as cards count), to the nearest
fn gb(bytes: u64) -> u64 {
    (bytes + (1 << 29)) >> 30
}

/// The model of a reference, whatever its digest: the one in use may have
/// been set up with an earlier one
fn known(reference: &str) -> Option<&'static Model> {
    let tag = |reference: &'_ str| reference.split('@').next().unwrap_or_default().to_owned();
    MODELS
        .iter()
        .find(|model| tag(model.reference) == tag(reference))
}

/// A model's name, from its reference
fn name(reference: &str) -> &str {
    known(reference).map_or(reference, |model| model.name)
}

/// Whether this account can have it: Goose is made for x86_64 only, the
/// tools come from Homebrew, which is one account's, and at least one model fits its memory
fn possible(memory: u64) -> bool {
    cfg!(target_arch = "x86_64")
        && crate::devtools::brew_is_ours()
        && MODELS.iter().any(|model| fits(model, memory))
}

/// Whether it is offered: never on a child's account
fn offered(memory: u64) -> bool {
    possible(memory) && !crate::housekeeping::is_child()
}

impl Ai {
    pub fn new() -> Self {
        Ai {
            allowed: offered(crate::hardware::hardware().memory_gb),
            status: read(),
            ..Default::default()
        }
    }

    pub fn update(&mut self, message: Message) -> Option<Run> {
        match message {
            Message::Open => {
                self.open = true;
                self.status = read();
                // The model in use shows as picked
                if let Some(in_use) = self.status.ready() {
                    self.chosen = self
                        .chosen
                        .or_else(|| MODELS.iter().position(|model| model.name == name(in_use)));
                }
            }
            Message::Close => self.open = false,
            Message::Pick(n) => self.chosen = Some(n),
            Message::Install => {
                let model = MODELS.get(self.chosen?)?;
                self.status = Status::Installing(model.reference.to_owned());
                self.asked = Some((Instant::now(), written()));
                return Some(Run::Setup(model.reference));
            }
            Message::Launch => return Some(Run::Goose),
            Message::AskRemove => self.asking = true,
            Message::KeepIt => self.asking = false,
            Message::Remove => {
                self.asking = false;
                self.status = Status::Removing;
                return Some(Run::Remove);
            }
            Message::Over => {
                self.status = read();
                self.pace = None;
            }
            Message::Read => {
                match (&self.status, self.asked) {
                    // (a setup just asked for writes its state a moment later)
                    (Status::Installing(model), Some((asked, before))) if written() == before => {
                        if asked.elapsed() >= STARTS_WITHIN {
                            self.status = Status::Failed {
                                model: model.clone(),
                                error: "stopped".into(),
                            };
                        }
                    }
                    _ => self.status = read(),
                }
                let done = match self.status {
                    Status::Downloading { done, .. } => Some(done),
                    _ => None,
                };
                self.pace = crate::common::Pace::follow(self.pace, done);
            }
        }
        None
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Escape takes Remove's question back first (tools_view.rs)
    pub fn is_asking(&self) -> bool {
        self.asking
    }

    /// Remove's question: the model is several gigabytes to download again
    pub fn dialog(&self) -> Option<Element<'_, Message>> {
        if !self.asking {
            return None;
        }
        let model = match &self.status {
            Status::Ready(model) | Status::Failed { model, .. } => model.as_str(),
            _ => "",
        };
        let size = known(model).map_or_else(String::new, |model| size(model.download));
        Some(
            widget::dialog()
                .title(tr("Remove the AI assistant?"))
                .body(fill(
                    tr("Its tools and its model ({}) are deleted from this computer. You can set it up again later: the model then downloads again."),
                    &size,
                ))
                .primary_action(
                    widget::button::destructive(tr("Remove")).on_press(Message::Remove),
                )
                .secondary_action(
                    widget::button::standard(tr("Cancel")).on_press(Message::KeepIt),
                )
                .into(),
        )
    }

    pub fn allowed(&self) -> bool {
        self.allowed
    }

    /// A setup runs: the window reads its progress every second (tools.rs)
    pub fn watching(&self) -> bool {
        self.status.working()
    }

    /// The setup's progress, said in a caption
    fn progress(&self) -> Option<(String, String)> {
        Some(match &self.status {
            Status::Installing(_) => (
                tr("Installing the assistant").to_owned(),
                tr("Goose, llmman and the read-only tools, with Homebrew.").to_owned(),
            ),
            Status::Downloading { model, done, total } => (
                fill(tr("Downloading {}"), name(model)),
                fill(&fill(tr("{} of {}"), &size(*done)), &size(*total)),
            ),
            Status::Starting(model) => (
                fill(tr("Starting {}"), name(model)),
                tr("The first start fetches the engine that suits this computer.").to_owned(),
            ),
            _ => return None,
        })
    }

    /// Get help's row
    pub fn row<'a>(&self) -> Element<'a, Message> {
        let space_xs = theme::spacing().space_xs;
        let (caption, controls): (String, Vec<Element<'a, Message>>) = match &self.status {
            Status::Ready(model) => (
                fill(
                    tr("Ready, with {}. Nothing you type leaves this computer."),
                    name(model),
                ),
                vec![
                    widget::button::standard(tr("Change…"))
                        .on_press(Message::Open)
                        .into(),
                    widget::button::standard(tr("Open"))
                        .on_press(Message::Launch)
                        .into(),
                ],
            ),
            status => (
                // One line, so that the page never grows: the progress,
                // what went wrong, or what it is
                match (&self.status, self.progress()) {
                    (Status::Downloading { .. }, Some((title, caption))) => {
                        format!("{title}: {caption}")
                    }
                    (_, Some((title, _))) => format!("{title}…"),
                    (Status::Failed { .. }, _) => format!("{}.", tr("The setup did not finish")),
                    _ => tr("An AI on this computer. Nothing you type leaves it.").to_owned(),
                },
                vec![
                    // (once started, its page is where it goes on)
                    widget::button::standard(tr(if *status == Status::None {
                        "Set up…"
                    } else {
                        "Show"
                    }))
                    .on_press(Message::Open)
                    .into(),
                ],
            ),
        };
        let mut icon = state_icon("chat-symbolic", false);
        if matches!(self.status, Status::Failed { .. }) {
            icon = crate::style::warned(icon);
        }
        settings::item_row(vec![
            icon,
            label(tr("AI assistant"), caption),
            widget::row::with_children(controls)
                .spacing(space_xs)
                .into(),
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// Where the assistant stands, above the models: being set up, ready
    /// or failed
    fn state_row<'a>(&self) -> Option<Element<'a, Message>> {
        let cosmic::cosmic_theme::Spacing {
            space_xs, space_s, ..
        } = theme::spacing();
        let spinner = || -> Element<'a, Message> {
            widget::progress_bar::indeterminate_circular()
                .size(24.0)
                .into()
        };
        let row: Vec<Element<'a, Message>> = match &self.status {
            Status::None => return None,
            Status::Downloading { done, total, .. } => {
                let (title, size) = self.progress()?;
                let share = if *total > 0 {
                    *done as f32 / *total as f32
                } else {
                    0.0
                };
                let mut figures = vec![crate::common::percent(share), size];
                figures.extend(
                    self.pace
                        .and_then(|pace| pace.left(*done, *total))
                        .map(crate::common::time_left),
                );
                vec![
                    state_icon("folder-download-symbolic", false),
                    crate::common::progress_text(title, share, figures),
                ]
            }
            Status::Installing(_) | Status::Starting(_) => {
                let (title, caption) = self.progress()?;
                vec![spinner(), crate::common::status_text(title, caption)]
            }
            Status::Removing => vec![
                spinner(),
                crate::common::status_text(tr("Removing the assistant").to_owned(), String::new()),
            ],
            Status::Ready(model) => vec![
                standing_icon(Standing::Good),
                crate::common::status_text(
                    fill(tr("Ready, with {}"), name(model)),
                    tr("Goose asks it, on this computer only.").to_owned(),
                ),
                widget::row::with_capacity(2)
                    .spacing(space_xs)
                    .push(widget::button::standard(tr("Remove…")).on_press(Message::AskRemove))
                    .push(widget::button::standard(tr("Open")).on_press(Message::Launch))
                    .into(),
            ],
            Status::Failed { error, .. } => vec![
                standing_icon(Standing::Warns),
                crate::common::status_text(
                    tr("The setup did not finish").to_owned(),
                    tr(match error.as_str() {
                        "homebrew" => "Homebrew is not set up yet.",
                        "arch" => "Goose runs on x86_64 computers only.",
                        "install" => {
                            "Homebrew could not install the assistant’s tools. Check the connection, then try again."
                        }
                        "server" => "The model server did not start. Restart the computer, then try again.",
                        "start" => {
                            "The model did not start: this computer may not have the memory it needs."
                        }
                        "stopped" => "The setup stopped before the end.",
                        _ => "The download did not finish. Check the connection, then try again.",
                    })
                    .to_owned(),
                ),
                widget::button::standard(tr("Remove…"))
                    .on_press(Message::AskRemove)
                    .into(),
            ],
        };
        Some(
            settings::section()
                .add(
                    settings::item_row(row)
                        .spacing(space_s)
                        .align_y(Alignment::Center),
                )
                .into(),
        )
    }

    /// Where it stands, the models to pick, then what Install downloads
    pub fn view<'a>(&self) -> Element<'a, Message> {
        let cosmic::cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let machine = Machine::this();
        let memory = machine.memory_gb;
        let best = recommended(machine);
        let busy = self.status.working() || self.status == Status::Removing;
        let mut section = settings::section();
        for (n, model) in MODELS.iter().enumerate() {
            let fits = fits(model, memory);
            let caption = if fits {
                let caption = [
                    size(model.download).as_str(),
                    &model.memory_gb.to_string(),
                    model.maker,
                    model.licence,
                ]
                .iter()
                .fold(
                    tr("{} to download, for {} GB of memory. By {}, {} license.").to_owned(),
                    |text, value| fill(&text, value),
                );
                if quick(model, machine) {
                    caption
                } else {
                    let slow = fill(
                        tr("Slow here: quick with a {} GB graphics card."),
                        &model.card_gb.to_string(),
                    );
                    format!("{caption} {slow}")
                }
            } else {
                fill(
                    &fill(
                        tr("Needs {} GB of memory: this computer has {} GB."),
                        &model.memory_gb.to_string(),
                    ),
                    &memory.to_string(),
                )
            };
            let mut title = widget::row::with_capacity(2)
                .spacing(space_xxs)
                .align_y(Alignment::Center)
                .push(row_title(model.name));
            if best == Some(n) {
                title = title.push(crate::common::symbol("starred-symbolic", 16));
            }
            let pick = (fits && !busy).then_some(Message::Pick(n));
            let radio = widget::radio("", n, self.chosen, Message::Pick);
            let row = settings::item_row(vec![
                crate::common::two_lines(title.into(), caption),
                if fits && !busy {
                    radio.into()
                } else {
                    widget::space::horizontal().width(0).into()
                },
            ])
            .spacing(space_s);
            section = section.add(crate::common::switch_row(row, model.name, pick));
        }
        let star = widget::row::with_capacity(2)
            .spacing(space_xxs)
            .align_y(Alignment::Center)
            .push(crate::common::symbol("starred-symbolic", 14))
            .push(
                crate::style::caption(match machine.card_gb {
                    Some(card) => fill(
                        &fill(
                            tr("Recommended for this computer’s memory ({} GB) and graphics card ({} GB)."),
                            &memory.to_string(),
                        ),
                        &card.to_string(),
                    ),
                    None => fill(
                        tr("Recommended for this computer’s memory ({} GB). Its graphics card does not speed up AI."),
                        &memory.to_string(),
                    ),
                })
                .wrapping(cosmic::iced::core::text::Wrapping::Word)
                .width(Length::Fill),
            );
        let in_use = self.status.ready().and_then(known);
        let used = |model: &Model| in_use.is_some_and(|known| known.name == model.name);
        let chosen = self.chosen.map(|n| &MODELS[n]);
        let what = match chosen {
            Some(model) if used(model) => tr("In use. Pick another model to change.").to_owned(),
            Some(model) => fill(
                &fill(
                    tr(if in_use.is_some() {
                        "To download: {} ({})."
                    } else {
                        "To download: {} ({}) and the assistant."
                    }),
                    model.name,
                ),
                &size(model.download),
            ),
            None => tr("Pick a model.").to_owned(),
        };
        let install = chosen.filter(|model| !busy && fits(model, memory) && !used(model));
        let mut page = widget::column::with_capacity(5).spacing(space_s);
        if let Some(state) = self.state_row() {
            page = page.push(state);
        }
        page.push(text::heading(tr("Choose its model")).width(Length::Fill))
            .push(section)
            .push(star)
            .push(
                widget::row::with_capacity(2)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(crate::style::caption(what).width(Length::Fill))
                    .push(
                        widget::button::suggested(tr("Install"))
                            .on_press_maybe(install.map(|_| Message::Install)),
                    ),
            )
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Offered to the adult Homebrew belongs to, never to a child
    #[test]
    #[cfg_attr(
        not(target_arch = "x86_64"),
        ignore = "the assistant is for x86_64 only"
    )]
    fn never_offered_to_a_child() {
        let host = sterenn_core::host::Host::new("ai-offered");
        host.set_env("USER", "lea");
        // (the tests' own file: Homebrew is this account's)
        assert!(!offered(32), "without Homebrew");
        host.write(crate::devtools::BREW, "");
        assert!(offered(32) && !offered(8));
        host.write("/var/lib/sterenn/parental-rules/lea.json", "{}");
        assert!(!offered(32));
        host.set_env("USER", "marie");
        assert!(offered(32));
    }

    /// A setup that ends before its first word, on a full disk for example:
    /// what an earlier one wrote does not speak for it
    #[test]
    fn a_setup_that_never_began() {
        let host = sterenn_core::host::Host::new("ai-began");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        let file = "/home/lea/.local/state/sterenn-ai/state";
        for earlier in ["", "step=failed\nmodel=old\nerror=download\n"] {
            if !earlier.is_empty() {
                host.write(file, earlier);
            }
            let mut ai = Ai {
                chosen: Some(0),
                ..Default::default()
            };
            ai.update(Message::Install);
            ai.update(Message::Read);
            assert!(ai.watching(), "it starts");
            let (_, before) = ai.asked.expect("asked for");
            ai.asked = Instant::now()
                .checked_sub(STARTS_WITHIN)
                .map(|at| (at, before));
            ai.update(Message::Read);
            let stopped = Status::Failed {
                model: MODELS[0].reference.to_owned(),
                error: "stopped".into(),
            };
            assert_eq!(ai.status, stopped);
        }
        // Its first word, then what it says goes on
        let mut ai = Ai {
            chosen: Some(0),
            ..Default::default()
        };
        ai.update(Message::Install);
        ai.asked = Some((Instant::now(), None));
        host.write(file, "step=ready\nmodel=new\n");
        ai.update(Message::Read);
        assert_eq!(ai.status, Status::Ready("new".to_owned()));
    }

    /// The biggest model that fits and answers quickly: Ministral 3 14B
    /// only with a graphics card that holds it, Qwen3.6 35B-A3B (3 billion
    /// parameters a word) on the processor too
    #[test]
    fn the_biggest_model_that_fits_and_is_quick() {
        let on = |memory_gb, card_gb| recommended(Machine { memory_gb, card_gb });
        assert_eq!(on(8, None), None);
        assert_eq!(on(15, None), Some(0));
        assert_eq!(on(16, Some(8)), Some(0));
        assert_eq!(on(24, None), Some(0));
        assert_eq!(on(24, Some(8)), Some(0));
        assert_eq!(on(24, Some(12)), Some(2));
        assert_eq!(on(32, None), Some(3));
        assert_eq!(on(64, Some(16)), Some(3));
    }

    #[test]
    fn reads_the_graphics_card_memory() {
        assert_eq!(nvidia_gb("8188\n"), Some(8));
        assert_eq!(nvidia_gb("4096\n12282\n"), Some(12));
        assert_eq!(nvidia_gb("[N/A]\n"), None);
        assert_eq!(nvidia_gb(""), None);
        // An RX 7600 (8 GB), an APU's 512 MB share
        assert_eq!(amd_gb(&[8_573_157_376]), Some(8));
        assert_eq!(amd_gb(&[536_870_912]), None);
        assert_eq!(amd_gb(&[536_870_912, 17_163_091_968]), Some(16));
        assert_eq!(amd_gb(&[]), None);
    }

    #[test]
    fn reads_the_state_file() {
        let alive = |_: &str| true;
        assert_eq!(parse("", alive), Status::None);
        assert_eq!(
            parse(
                "pid=12\nstep=model\nmodel=qwen3.5:9b-q4_K_M\ndone=10\ntotal=40\n",
                alive
            ),
            Status::Downloading {
                model: "qwen3.5:9b-q4_K_M".into(),
                done: 10,
                total: 40
            }
        );
        assert_eq!(
            parse("pid=12\nstep=ready\nmodel=granite4.2:8b-q4_K_M\n", |_| {
                false
            }),
            Status::Ready("granite4.2:8b-q4_K_M".into())
        );
        // The setup's process is gone: it stopped before the end
        assert_eq!(
            parse("pid=12\nstep=engine\nmodel=m\n", |_| false),
            Status::Failed {
                model: "m".into(),
                error: "stopped".into()
            }
        );
        // Set up before the models had a digest, or with another one
        assert_eq!(name("qwen3.6:35b-a3b-q4_K_M"), "Qwen3.6 35B-A3B");
        assert_eq!(name("qwen3.6:35b-a3b-q4_K_M@sha256:0"), "Qwen3.6 35B-A3B");
        assert_eq!(name(MODELS[0].reference), MODELS[0].name);
        assert_eq!(name("other:1b"), "other:1b");
    }

    /// The references are those the setup script accepts, by digest
    #[test]
    fn references_have_a_digest() {
        for model in MODELS {
            let reference = model.reference;
            let (tag, digest) = reference.split_once("@sha256:").expect(reference);
            assert!(
                tag.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "./:_-".contains(c)),
                "{reference}"
            );
            assert!(digest.len() == 64 && digest.chars().all(|c| c.is_ascii_hexdigit()));
        }
    }
}
