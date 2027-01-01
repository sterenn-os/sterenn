// Developer tools that Sterenn OS offers to install without a terminal:
// the same list in the first steps tour (main.rs) and in Control Center's
// Install apps page (more.rs), installed the same way.

use crate::{after_close, failure, host};
use std::collections::BTreeSet;
use std::path::Path;

/// Bitwarden's Flathub app, offered by the tour's "Your passwords" page and
/// by Tools' Passwords list. Once it is installed, both open Firefox on the
/// Bitwarden extension's page: one click on "Add to Firefox", for this
/// account only (a Firefox policy would add it for every account)
pub const BITWARDEN: &str = "com.bitwarden.desktop";
pub const BITWARDEN_EXTENSION: &[&str] = &[
    "flatpak",
    "run",
    "org.mozilla.firefox",
    "https://addons.mozilla.org/firefox/addon/bitwarden-password-manager/",
];

pub const BREW: &str = "/home/linuxbrew/.linuxbrew/bin/brew";
const BREW_PREFIX: &str = "/home/linuxbrew/.linuxbrew";

/// Tells the code editors to open development containers with Podman
const DEV_CONTAINERS: &str = "/usr/libexec/sterenn-dev-containers";

/// Whether this account can install with Homebrew: it belongs to the first
/// one (brew-setup.service)
pub fn brew_is_ours() -> bool {
    use std::os::unix::fs::MetadataExt;
    let owner = |path: &Path| std::fs::metadata(path).ok().map(|data| data.uid());
    let me = owner(Path::new("/proc/self"));
    me.is_some() && owner(&host::file(BREW)) == me
}

/// Whether Homebrew is set up. A child's is closed to the other accounts, which
/// cannot look into its folder (sterenn-parental-helper)
pub fn brew_is_there() -> bool {
    host::file(BREW).try_exists().unwrap_or(true)
}

/// Git LFS, which Git only uses once the account's settings name it
const GIT_LFS: &str = "git-lfs";

fn brew_has_formula(name: &str) -> bool {
    host::file(BREW_PREFIX).join("Cellar").join(name).is_dir()
}

fn brew_has_cask(name: &str) -> bool {
    host::file(BREW_PREFIX).join("Caskroom").join(name).is_dir()
}

/// Developer tools, as in `ujust install-dev-tools` (Bluefin's menu), but
/// picked in the tour: Homebrew formulas and casks for the user, Podman
/// Desktop, Bruno (API client), DBeaver (databases), Dev Toolbox (JSON,
/// Base64, hashes...) and the Arduino IDE from Flathub. Lima stays with ujust
/// (its setup needs a restart).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolKind {
    /// Homebrew formulas (the first one tells if it is installed)
    Formula(&'static [&'static str]),
    /// A Homebrew cask, its name in the ublue-os tap or Homebrew's
    Cask(&'static str, bool),
    Flatpak(&'static str),
}

pub struct DevTool {
    pub name: &'static str,
    pub kind: ToolKind,
}

/// Groups of developer tools: a heading, then its tools
pub const DEV_TOOLS: &[(&str, &[DevTool])] = &[
    (
        "Containers",
        &[
            DevTool {
                name: "Docker",
                kind: ToolKind::Formula(&["docker", "docker-compose", "lazydocker", "dive"]),
            },
            DevTool {
                name: "Podman Desktop",
                kind: ToolKind::Flatpak("io.podman_desktop.PodmanDesktop"),
            },
        ],
    ),
    (
        "Code editors",
        &[
            DevTool {
                name: "VS Code",
                kind: ToolKind::Cask("visual-studio-code-linux", true),
            },
            DevTool {
                name: "VSCodium",
                kind: ToolKind::Cask("vscodium-linux", true),
            },
            DevTool {
                name: "Zed",
                kind: ToolKind::Cask("zed", false),
            },
            DevTool {
                name: "JetBrains Toolbox",
                kind: ToolKind::Cask("jetbrains-toolbox-linux", true),
            },
            DevTool {
                name: "Antigravity",
                kind: ToolKind::Cask("antigravity-ide-linux", true),
            },
            DevTool {
                name: "Arduino IDE",
                kind: ToolKind::Flatpak("cc.arduino.IDE2"),
            },
        ],
    ),
    (
        "In the terminal",
        &[
            DevTool {
                name: "Neovim",
                kind: ToolKind::Formula(&["neovim"]),
            },
            DevTool {
                name: "Helix",
                kind: ToolKind::Formula(&["helix"]),
            },
            DevTool {
                name: "vim",
                kind: ToolKind::Formula(&["vim"]),
            },
            DevTool {
                name: "micro",
                kind: ToolKind::Formula(&["micro"]),
            },
        ],
    ),
    (
        "Other tools",
        &[
            DevTool {
                name: "Bruno",
                kind: ToolKind::Flatpak("com.usebruno.Bruno"),
            },
            DevTool {
                name: "Dev Toolbox",
                kind: ToolKind::Flatpak("me.iepure.devtoolbox"),
            },
            DevTool {
                name: "DBeaver",
                kind: ToolKind::Flatpak("io.dbeaver.DBeaverCommunity"),
            },
            DevTool {
                name: "Git LFS",
                kind: ToolKind::Formula(&["git-lfs"]),
            },
        ],
    ),
];

/// Every developer tool, numbered in the order of DEV_TOOLS
pub fn dev_tools() -> impl Iterator<Item = &'static DevTool> {
    DEV_TOOLS.iter().flat_map(|(_, tools)| tools.iter())
}

/// The Homebrew tools that are installed (numbers of dev_tools())
pub fn brew_installed() -> BTreeSet<usize> {
    dev_tools()
        .enumerate()
        .filter(|(_, tool)| match tool.kind {
            ToolKind::Formula(names) => brew_has_formula(names[0]),
            ToolKind::Cask(name, _) => brew_has_cask(name),
            ToolKind::Flatpak(_) => false,
        })
        .map(|(i, _)| i)
        .collect()
}

/// Runs brew as the user. Err: what it wrote on its error output.
async fn brew(args: Vec<String>) -> Result<(), String> {
    run(Path::new(BREW), args).await
}

/// Adds Git LFS to the account's Git settings ("install"), or takes it out
/// of them ("uninstall"). Never the hooks of a repository (--skip-repo).
async fn git_lfs(action: &str) -> Result<(), String> {
    let program = Path::new(BREW_PREFIX).join("bin").join(GIT_LFS);
    run(&program, vec![action.to_owned(), "--skip-repo".to_owned()]).await
}

/// Runs a program as the user. Err: what it wrote on its error
/// output.
async fn run(program: &Path, args: Vec<String>) -> Result<(), String> {
    let name = program
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut command = tokio::process::Command::from(host::program(&program.to_string_lossy()));
    command
        .args(&args)
        .env("HOMEBREW_NO_ENV_HINTS", "1")
        .stdout(std::process::Stdio::null());
    let output = after_close::output(command, None)
        .await
        .map_err(|error| format!("{name}: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    eprintln!("{name} {args:?}: {}\n{error}", output.status);
    Err(format!(
        "{error}\n{name} {}: {}",
        args.join(" "),
        output.status
    ))
}

/// An error that stops nothing: told at the end, with the window or without
fn noted(error: String) -> String {
    after_close::step_failed(&failure::failure(&error));
    error
}

/// Several brew commands: all of them run, the errors add up
async fn brew_all(commands: Vec<Vec<String>>) -> Result<(), String> {
    let mut errors = Vec::new();
    let mut commands = commands.into_iter();
    while let Some(args) = commands.next() {
        let more = commands.len() > 0;
        if let Err(error) = after_close::step(more, brew(args)).await {
            errors.push(noted(error));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("\n"))
    }
}

/// Installs developer tools with Homebrew, as the user (like `ujust
/// install-dev-tools`, with the devcontainer CLI it always adds).
/// Err: brew's error output.
pub async fn brew_install(formulas: Vec<&'static str>, casks: Vec<String>) -> Result<(), String> {
    if casks.iter().any(|cask| cask.starts_with("ublue-os/tap/")) {
        // Already tapped, or the installs below say what is wrong
        let _ = after_close::step(true, brew(vec!["tap".into(), "ublue-os/tap".into()])).await;
    }
    if formulas.is_empty() && casks.is_empty() {
        return Ok(());
    }
    // The devcontainer CLI comes with any Homebrew tool: every editor can
    // use it
    let mut args = vec!["install".to_owned(), "devcontainer".to_owned()];
    args.extend(formulas.iter().map(|name| (*name).to_owned()));
    let mut commands = vec![args];
    let editors = !casks.is_empty();
    for cask in casks {
        commands.push(vec!["install".into(), "--cask".into(), cask]);
    }
    let more = editors || formulas.contains(&GIT_LFS);
    let installed = after_close::step(more, brew_all(commands)).await;
    if editors {
        // (what goes wrong is in the journal, the editors work without it)
        let _ = run(Path::new(DEV_CONTAINERS), Vec::new()).await;
    }
    if formulas.contains(&GIT_LFS) && brew_has_formula(GIT_LFS) {
        return installed.and(git_lfs("install").await.map_err(noted));
    }
    installed
}

/// Removes developer tools installed with Homebrew (their formulas or cask.
/// The devcontainer CLI stays, other tools may need it)
pub async fn brew_remove(formulas: Vec<&'static str>, casks: Vec<String>) -> Result<(), String> {
    if formulas.contains(&GIT_LFS) {
        // While its program is there: Git would fail on a program gone
        // (what goes wrong is in the journal, the tool goes anyway)
        let _ = git_lfs("uninstall").await;
    }
    let mut commands = Vec::new();
    if !formulas.is_empty() {
        let mut args = vec!["uninstall".to_owned(), "--formula".to_owned()];
        args.extend(formulas.iter().map(|name| (*name).to_owned()));
        commands.push(args);
    }
    for cask in casks {
        commands.push(vec!["uninstall".into(), "--cask".into(), cask]);
    }
    brew_all(commands).await
}

/// The Homebrew name of a cask (in the ublue-os tap or Homebrew's own)
pub fn cask_name(name: &str, tap: bool) -> String {
    if tap {
        format!("ublue-os/tap/{name}")
    } else {
        name.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_a_cask_with_its_tap() {
        assert_eq!(
            cask_name("visual-studio-code-linux", true),
            "ublue-os/tap/visual-studio-code-linux"
        );
        assert_eq!(cask_name("font-fira-code", false), "font-fira-code");
    }

    /// A folder that cannot be looked into (a file here, as tests run as root)
    /// is no reason to wait for Homebrew
    #[test]
    fn tells_a_closed_homebrew_from_none() {
        let host = host::Host::new("closed-brew");
        assert!(!brew_is_there());
        host.write("/home/linuxbrew", "");
        assert!(brew_is_there());
    }

    /// A list saved for another computer names its tools (transfer.rs): a
    /// name is one tool
    #[test]
    fn names_each_tool_once() {
        let mut names: Vec<&str> = dev_tools().map(|tool| tool.name).collect();
        let count = names.len();
        assert!(count > 10);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), count);
    }
}
