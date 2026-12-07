// Sterenn OS Tools, Get help: an AI assistant that runs on this computer,
// for experienced users (technical details shown), never on a child's
// account. Goose asks a model served on this computer (llmman), and reads
// how the computer is doing through read-only tools: it changes nothing.
// No model is imposed: the person picks one, each saying what it downloads
// and the memory it needs. /usr/libexec/sterenn-ai-assistant sets it all
// up in the account, as a user unit that goes on if the window closes;
// this page reads its progress from the state file it writes.

use crate::common::{Standing, dim_caption, fill, label, row_title, standing_icon, state_icon};
use crate::i18n::tr;
use crate::units::size;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, settings, text};
use cosmic::{Element, theme};
use std::path::{Path, PathBuf};

pub const ASSISTANT: &str = "/usr/libexec/sterenn-ai-assistant";

/// A model to pick: its name, its maker, its reference for llmman (Docker
/// Hub's ai/ models, 4-bit), what it downloads, and the memory a computer
/// needs to run it beside the desktop and a browser
pub struct Model {
    pub name: &'static str,
    pub maker: &'static str,
    pub reference: &'static str,
    pub download: u64,
    pub memory_gb: u64,
}

/// Open models (Apache 2.0), from the smallest computers up
pub const MODELS: &[Model] = &[
    Model {
        name: "Qwen3.5 9B",
        maker: "Alibaba",
        reference: "qwen3.5:9b-q4_K_M",
        download: 6_600_000_000,
        memory_gb: 16,
    },
    Model {
        name: "Granite 4.2 8B",
        maker: "IBM",
        reference: "granite4.2:8b-q4_K_M",
        download: 5_350_000_000,
        memory_gb: 16,
    },
    Model {
        name: "Ministral 3 14B",
        maker: "Mistral AI",
        reference: "ministral-3:14b-instruct-q4_K_M",
        download: 9_120_000_000,
        memory_gb: 24,
    },
    Model {
        name: "Qwen3.6 35B-A3B",
        maker: "Alibaba",
        reference: "qwen3.6:35b-a3b-q4_K_M",
        download: 23_030_000_000,
        memory_gb: 32,
    },
];

pub const TEXTS: &[&str] = &[
    "AI assistant",
    "Ask an AI on this computer what goes wrong. Nothing you type leaves it.",
    "Set up…",
    "Change…",
    "Ready, with {}. Nothing you type leaves this computer.",
    "It sees how this computer is doing and changes nothing. Its answers can be wrong.",
    "Choose its model",
    "{} to download, for {} GB of memory. By {}.",
    "Needs {} GB of memory: this computer has {} GB.",
    "Recommended for this computer’s memory ({} GB).",
    "To download: {} ({}) and the assistant.",
    "To download: {} ({}).",
    "In use.",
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
    "The model server did not start.",
    "The download did not finish. Check the connection, then try again.",
    "The model did not start: this computer may not have the memory it needs.",
    "The setup stopped before the end.",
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
    Remove,
    Removed,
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
}

fn state_file() -> PathBuf {
    let state = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| crate::system::home().join(".local/state"));
    state.join("sterenn-ai/state")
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

/// The biggest model that fits, the first of its size
pub fn recommended(memory_gb: u64) -> Option<usize> {
    let best = MODELS
        .iter()
        .filter(|model| fits(model, memory_gb))
        .map(|model| model.memory_gb)
        .max()?;
    MODELS.iter().position(|model| model.memory_gb == best)
}

/// A model's name, from its reference
fn name(reference: &str) -> &str {
    MODELS
        .iter()
        .find(|model| model.reference == reference)
        .map_or(reference, |model| model.name)
}

/// Whether this computer can have it: Goose is made for x86_64 only, the
/// tools come from Homebrew, and at least one model fits its memory
pub fn possible() -> bool {
    cfg!(target_arch = "x86_64")
        && Path::new(crate::devtools::BREW).exists()
        && recommended(crate::hardware::hardware().memory_gb).is_some()
}

impl Ai {
    pub fn new() -> Self {
        Ai {
            allowed: possible() && !crate::housekeeping::is_child(),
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
                        .or_else(|| MODELS.iter().position(|model| model.reference == in_use));
                }
            }
            Message::Close => self.open = false,
            Message::Pick(n) => self.chosen = Some(n),
            Message::Install => {
                let model = MODELS.get(self.chosen?)?;
                self.status = Status::Installing(model.reference.to_owned());
                return Some(Run::Setup(model.reference));
            }
            Message::Launch => return Some(Run::Goose),
            Message::Remove => {
                self.status = Status::Removing;
                return Some(Run::Remove);
            }
            Message::Removed | Message::Read => {
                // (a setup just asked for writes its state a moment later)
                let status = read();
                if !(self.status.working() && status == Status::None) {
                    self.status = status;
                }
            }
        }
        None
    }

    pub fn is_open(&self) -> bool {
        self.open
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
            _ => (
                // One line, so that the page never grows: the progress,
                // what went wrong, or what it is
                match (&self.status, self.progress()) {
                    (Status::Downloading { .. }, Some((title, caption))) => {
                        format!("{title}: {caption}")
                    }
                    (_, Some((title, _))) => format!("{title}…"),
                    (Status::Failed { .. }, _) => format!("{}.", tr("The setup did not finish")),
                    _ => tr(
                        "Ask an AI on this computer what goes wrong. Nothing you type leaves it.",
                    )
                    .to_owned(),
                },
                vec![
                    widget::button::standard(tr("Set up…"))
                        .on_press(Message::Open)
                        .into(),
                ],
            ),
        };
        settings::item_row(vec![
            state_icon("chat-symbolic", false),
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
            space_xxs,
            space_xs,
            space_s,
            ..
        } = theme::spacing();
        let spinner = || -> Element<'a, Message> {
            widget::progress_bar::indeterminate_circular()
                .size(24.0)
                .into()
        };
        let row: Vec<Element<'a, Message>> = match &self.status {
            Status::None => return None,
            Status::Downloading { done, total, .. } => {
                let (title, caption) = self.progress()?;
                let share = if *total > 0 {
                    *done as f32 / *total as f32
                } else {
                    0.0
                };
                vec![
                    state_icon("folder-download-symbolic", false),
                    widget::column::with_capacity(3)
                        .spacing(space_xxs)
                        .push(row_title(title))
                        .push(
                            widget::progress_bar::determinate_linear(share)
                                .width(Length::Fill)
                                .girth(6),
                        )
                        .push(dim_caption(caption))
                        .width(Length::Fill)
                        .into(),
                ]
            }
            Status::Installing(_) | Status::Starting(_) => {
                let (title, caption) = self.progress()?;
                vec![
                    spinner(),
                    crate::common::two_lines(row_title(title).into(), caption),
                ]
            }
            Status::Removing => vec![
                spinner(),
                row_title(tr("Removing the assistant"))
                    .width(Length::Fill)
                    .into(),
            ],
            Status::Ready(model) => vec![
                standing_icon(Standing::Good),
                crate::common::two_lines(
                    row_title(fill(tr("Ready, with {}"), name(model))).into(),
                    tr("Goose asks it, on this computer only.").to_owned(),
                ),
                widget::row::with_capacity(2)
                    .spacing(space_xs)
                    .push(widget::button::standard(tr("Remove")).on_press(Message::Remove))
                    .push(widget::button::standard(tr("Open")).on_press(Message::Launch))
                    .into(),
            ],
            Status::Failed { error, .. } => vec![
                standing_icon(Standing::Warns),
                crate::common::two_lines(
                    row_title(tr("The setup did not finish")).into(),
                    tr(match error.as_str() {
                        "homebrew" => "Homebrew is not set up yet.",
                        "arch" => "Goose runs on x86_64 computers only.",
                        "install" => {
                            "Homebrew could not install the assistant’s tools. Check the connection, then try again."
                        }
                        "server" => "The model server did not start.",
                        "start" => {
                            "The model did not start: this computer may not have the memory it needs."
                        }
                        "stopped" => "The setup stopped before the end.",
                        _ => "The download did not finish. Check the connection, then try again.",
                    })
                    .to_owned(),
                ),
                widget::button::standard(tr("Remove"))
                    .on_press(Message::Remove)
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
        let memory = crate::hardware::hardware().memory_gb;
        let best = recommended(memory);
        let busy = self.status.working() || self.status == Status::Removing;
        let mut section = settings::section();
        for (n, model) in MODELS.iter().enumerate() {
            let fits = fits(model, memory);
            let caption = if fits {
                fill(
                    &fill(
                        &fill(
                            tr("{} to download, for {} GB of memory. By {}."),
                            &size(model.download),
                        ),
                        &model.memory_gb.to_string(),
                    ),
                    model.maker,
                )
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
            .push(text::caption(fill(
                tr("Recommended for this computer’s memory ({} GB)."),
                &memory.to_string(),
            )));
        let in_use = self.status.ready();
        let chosen = self.chosen.map(|n| &MODELS[n]);
        let what = match chosen {
            Some(model) if in_use == Some(model.reference) => tr("In use.").to_owned(),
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
        let install =
            chosen.filter(|model| !busy && fits(model, memory) && in_use != Some(model.reference));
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
                    .push(text::caption(what).width(Length::Fill))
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

    #[test]
    fn the_biggest_model_that_fits() {
        assert_eq!(recommended(8), None);
        assert_eq!(recommended(15), Some(0));
        assert_eq!(recommended(16), Some(0));
        assert_eq!(recommended(24), Some(2));
        assert_eq!(recommended(64), Some(3));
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
        assert_eq!(name("qwen3.6:35b-a3b-q4_K_M"), "Qwen3.6 35B-A3B");
    }

    /// The references are those the setup script accepts
    #[test]
    fn references_are_plain() {
        for model in MODELS {
            assert!(
                model
                    .reference
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "./:_-".contains(c)),
                "{}",
                model.reference
            );
        }
    }
}
