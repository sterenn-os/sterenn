// Parental controls: what a child whose applications are validated may
// run, and what the service stops (parental_watch.rs): the applications
// not allowed, the downloaded programs, the scripts that are not the
// system's and the programs of containers. For the other children, only
// the apps installed for them alone, until a parent allows them. A process
// is read from /proc; for an interpreter (a shell, Python, the loader...),
// what counts is the file its command line runs.

use super::*;

/// What a child may run
#[derive(Debug, Default)]
pub struct Policy {
    /// Flatpak app ids of the allowed applications (any other Flatpak is
    /// stopped, even one installed later or for the child alone, until a
    /// parent allows it)
    flatpaks: BTreeSet<String>,
    /// Programs of the system of the applications not allowed (a program
    /// also started by an allowed application stays allowed)
    programs: BTreeSet<PathBuf>,
    /// Application names, by Flatpak app id and by program (for the child's
    /// message)
    names: BTreeMap<String, String>,
    /// Launcher ids, the same way (what the child can ask a parent for)
    launchers: BTreeMap<String, String>,
    /// Only the Flatpaks are checked (a child whose applications are not
    /// validated: the apps installed for it alone wait for a parent)
    only_flatpaks: bool,
}

/// Why a process of a child is stopped
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    /// An application not allowed: its name
    App(String),
    /// A downloaded program: its file name (or its script's, or the file
    /// name of the program the system's loader was asked to run)
    Downloaded(String),
    /// An interpreter (Python, Perl, Node...) running code that is not a
    /// script of the system: typed in, read from its input, or a module: the
    /// interpreter's name
    Code(String),
}

impl Policy {
    pub fn new(apps: &[App], allowed: &BTreeSet<String>) -> Policy {
        let mut policy = Policy::default();
        let mut kept = BTreeSet::new();
        for app in apps {
            let ok = allowed.contains(&app.id);
            if let Some(id) = &app.flatpak {
                policy.names.insert(id.clone(), app.name.clone());
                // A Flatpak's main launcher has its id
                if app.id == *id || !policy.launchers.contains_key(id) {
                    policy.launchers.insert(id.clone(), app.id.clone());
                }
                if ok {
                    policy.flatpaks.insert(id.clone());
                }
            } else if let Some(program) = &app.program {
                let key = program.to_string_lossy().into_owned();
                policy.names.insert(key.clone(), app.name.clone());
                policy
                    .launchers
                    .entry(key)
                    .or_insert_with(|| app.id.clone());
                if ok {
                    kept.insert(program.clone());
                } else {
                    policy.programs.insert(program.clone());
                }
            }
        }
        // (an app of the child's own Flatpak installation, once a parent
        // allowed it: the system's list does not have it)
        policy.flatpaks.extend(allowed.iter().cloned());
        // Never the programs every session needs, even if a launcher starts them
        for essential in ESSENTIAL {
            kept.insert(PathBuf::from(essential));
        }
        policy
            .programs
            .retain(|p| !kept.contains(p) && !ESSENTIAL_DIRS.iter().any(|d| p.starts_with(d)));
        policy
    }

    /// For a child whose applications are not validated: the system's
    /// Flatpaks (`system`) run, those installed for the child alone once a
    /// parent allowed them (installing asks a parent, as for the system's)
    pub fn own_only(system: &BTreeSet<String>, allowed: &BTreeSet<String>) -> Policy {
        Policy {
            flatpaks: system.union(allowed).cloned().collect(),
            only_flatpaks: true,
            ..Policy::default()
        }
    }

    /// The same, and KDE Connect's programs stopped too, however they were
    /// started: a child who may not link a phone (Rules::phone)
    pub fn without_phone(mut self) -> Policy {
        for program in KDE_CONNECT {
            self.programs.insert(PathBuf::from(program));
            self.names
                .insert((*program).to_owned(), "KDE Connect".to_owned());
        }
        self
    }

    /// The launcher of the application a process is of, when it has one. A
    /// Flatpak the system does not have (installed for the child alone):
    /// its id, that of its main launcher.
    pub fn launcher(&self, process: &Process) -> Option<String> {
        if let Some(id) = flatpak_of(&process.cgroup) {
            return Some(self.launchers.get(&id).cloned().unwrap_or(id));
        }
        let key = process.exe.as_deref()?.to_string_lossy().into_owned();
        self.launchers.get(&key).cloned()
    }

    /// Whether a process must stop. `place` tells where a file one of its
    /// arguments names is, as the process sees it (see [`Process::place`]).
    pub fn check(&self, process: &Process, place: &dyn Fn(&str) -> Place) -> Option<Stop> {
        // A Flatpak's processes (games of Steam included, whatever their
        // files) go with the Flatpak. For an allowed one, only what runs in
        // its sandbox: the name of a control group is the session's to
        // choose, so a program of the system there is checked as any other.
        if let Some(id) = flatpak_of(&process.cgroup) {
            if !self.flatpaks.contains(&id) {
                let name = self.names.get(&id).cloned();
                return Some(Stop::App(name.unwrap_or_else(|| short_name(&id))));
            }
            if !process.host_root && !process.host_program {
                return None;
            }
        }
        if self.only_flatpaks {
            return None;
        }
        let exe = process.exe.as_deref()?;
        // In a folder the child can write to, or a file of its own wherever
        // it is: the programs of a container (Toolbox, Distrobox, Podman)
        // look like the system's (/usr/bin/...) but are the child's files
        if is_downloaded(exe) || process.exe_owner.is_some_and(|owner| owner != 0) {
            return Some(Stop::Downloaded(file_name(exe)));
        }
        if self.programs.contains(exe) {
            let key = exe.to_string_lossy().into_owned();
            return Some(Stop::App(self.names.get(&key).cloned().unwrap_or(key)));
        }
        // What an interpreter or the system's loader runs
        let kind = interpreter(exe)?;
        match (kind, script(exe, &process.args)) {
            (_, Script::File(file)) => match place(file) {
                Place::Theirs => Some(Stop::Downloaded(file_name(Path::new(file)))),
                Place::System => None,
                // Not a file: a class name (Java), a module of its own
                Place::Missing if kind == Interpreter::Code => Some(Stop::Code(file_name(exe))),
                Place::Missing => None,
            },
            // Code typed in, read from the input, a module (which Python
            // also looks for in the current folder), or an interactive
            // interpreter
            (Interpreter::Code, _) => Some(Stop::Code(file_name(exe))),
            // A shell's own commands: each program they start is checked
            (Interpreter::Shell | Interpreter::Loader, _) => None,
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where a file named on a command line is, as its process sees it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// In a folder the child can write to, or a file of its own
    Theirs,
    /// A file of the system (root's, elsewhere)
    System,
    /// No such file
    Missing,
}

/// The programs that run other code
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Interpreter {
    /// A shell: its scripts from the child's folders are stopped, not its
    /// own commands (every session needs it, xdg-open is a script)
    Shell,
    /// Python, Perl, Node...: only the system's own scripts run
    Code,
    /// The system's loader (ld-linux), which can start a program that is
    /// not executable, or not where the kernel would look
    Loader,
}

const SHELLS: &[&str] = &[
    "sh", "bash", "dash", "ash", "zsh", "ksh", "mksh", "fish", "tcsh", "csh",
];
const CODE: &[&str] = &[
    "python", "perl", "ruby", "node", "nodejs", "lua", "luajit", "php", "tclsh", "wish", "java",
    "gjs", "guile", "julia", "Rscript",
];

/// A program's file name without its version (python3.14, perl5.40.2 and
/// lua5.4 are python, perl and lua)
fn base_name(program: &Path) -> Option<&str> {
    let name = program.file_name()?.to_str()?;
    Some(name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
}

/// The kind of interpreter a program is, by its file name
pub fn interpreter(program: &Path) -> Option<Interpreter> {
    let name = program.file_name()?.to_str()?;
    if name.starts_with("ld-linux")
        || (name.starts_with("ld-") && name.contains(".so"))
        || name == "ld.so"
    {
        return Some(Interpreter::Loader);
    }
    let base = base_name(program)?;
    if SHELLS.contains(&base) {
        Some(Interpreter::Shell)
    } else if CODE.contains(&base) {
        Some(Interpreter::Code)
    } else {
        None
    }
}

/// What an interpreter's command line runs
#[derive(Debug, PartialEq, Eq)]
pub enum Script<'a> {
    /// A file (a script, a Java archive, the loader's program)
    File(&'a str),
    /// Code given on the command line (-c, -e), or a module (-m)
    Inline,
    /// Its input, or nothing: an interactive interpreter
    Input,
}

/// How an interpreter reads its options, enough to find its script
struct Options {
    /// Followed by a value (the next argument)
    with_value: &'static [&'static str],
    /// Followed by code, or a module: alone (node -e), or as a letter in a
    /// group of short options (bash -ec, python3 -Sc)
    inline: &'static [&'static str],
    inline_letters: &'static [char],
    /// Followed by the file it runs
    file: &'static [&'static str],
}

fn options(kind: Interpreter, base: &str) -> Options {
    let none = Options {
        with_value: &[],
        inline: &[],
        inline_letters: &[],
        file: &[],
    };
    match (kind, base) {
        (Interpreter::Shell, _) => Options {
            with_value: &["-o", "+o", "-O", "+O", "--rcfile", "--init-file"],
            inline_letters: &['c'],
            ..none
        },
        (Interpreter::Loader, _) => Options {
            with_value: &[
                "--library-path",
                "--inhibit-rpath",
                "--audit",
                "--preload",
                "--argv0",
                "--glibc-hwcaps-prepend",
                "--glibc-hwcaps-mask",
            ],
            ..none
        },
        (_, "python") => Options {
            with_value: &["-X", "-W", "-Q", "--check-hash-based-pycs"],
            inline_letters: &['c', 'm'],
            ..none
        },
        (_, "perl") => Options {
            inline_letters: &['e', 'E'],
            ..none
        },
        (_, "ruby") => Options {
            with_value: &["-I", "-r", "-C"],
            inline_letters: &['e'],
            ..none
        },
        (_, "node" | "nodejs") => Options {
            with_value: &[
                "-r",
                "--require",
                "--import",
                "--loader",
                "-C",
                "--conditions",
            ],
            inline: &["-e", "--eval", "-p", "--print"],
            ..none
        },
        (_, "lua" | "luajit") => Options {
            with_value: &["-l"],
            inline_letters: &['e'],
            ..none
        },
        (_, "php") => Options {
            with_value: &["-c", "-d", "-z"],
            inline: &["-r", "-B", "-R", "-E"],
            file: &["-f"],
            ..none
        },
        (_, "java") => Options {
            with_value: &[
                "-cp",
                "-classpath",
                "--class-path",
                "-p",
                "--module-path",
                "--add-modules",
            ],
            inline: &["-m", "--module"],
            file: &["-jar"],
            ..none
        },
        (_, "gjs") => Options {
            with_value: &[
                "-I",
                "--include-path",
                "--coverage-prefix",
                "--coverage-output",
            ],
            inline: &["-c", "--command"],
            file: &["-m", "--module"],
            ..none
        },
        (_, "guile") => Options {
            with_value: &["-L", "-C", "-x", "-l", "-e"],
            inline: &["-c"],
            file: &["-s"],
            ..none
        },
        (_, "julia" | "Rscript") => Options {
            inline: &["-e", "--eval", "-E", "--print"],
            ..none
        },
        _ => none,
    }
}

/// The script an interpreter runs, from its command line (the program's
/// own name first): its first argument that is not an option
pub fn script<'a>(program: &Path, args: &'a [String]) -> Script<'a> {
    let Some(kind) = interpreter(program) else {
        return Script::Input;
    };
    let options = options(kind, base_name(program).unwrap_or_default());
    let mut words = args.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        if word == "--" || options.file.contains(&word) {
            return words.next().map_or(Script::Input, Script::File);
        }
        if word == "-" || (kind == Interpreter::Shell && word == "-s") {
            return Script::Input;
        }
        if options.inline.contains(&word) {
            return Script::Inline;
        }
        if options.with_value.contains(&word) {
            words.next();
            continue;
        }
        if let Some(letters) = word.strip_prefix('-').or_else(|| word.strip_prefix('+')) {
            // (a long option, --version, is not a group of letters)
            if !letters.starts_with('-')
                && letters.chars().any(|c| options.inline_letters.contains(&c))
            {
                return Script::Inline;
            }
            continue;
        }
        return Script::File(word);
    }
    Script::Input
}

/// Programs never stopped: what every session needs, even if a launcher
/// starts them
const ESSENTIAL: &[&str] = &[
    "/usr/bin/bash",
    "/usr/bin/sh",
    "/usr/bin/env",
    "/usr/bin/flatpak",
    "/usr/bin/xdg-open",
    "/usr/bin/bwrap",
];
/// ... nor the session's own (COSMIC's settings, panel, files' helpers)
const ESSENTIAL_DIRS: &[&str] = &["/usr/libexec/"];

/// KDE Connect: its daemon (which talks to the phones) and its windows
const KDE_CONNECT: &[&str] = &[
    "/usr/bin/kdeconnectd",
    "/usr/bin/kdeconnect-app",
    "/usr/bin/kdeconnect-cli",
    "/usr/bin/kdeconnect-handler",
    "/usr/bin/kdeconnect-indicator",
    "/usr/bin/kdeconnect-sms",
];

/// A process of a child account, read from /proc
#[derive(Debug, Default)]
pub struct Process {
    pub pid: u32,
    /// Its program, as the process sees it (in its own mount namespace)
    pub exe: Option<PathBuf>,
    /// The owner of its program's file
    pub exe_owner: Option<u32>,
    pub cgroup: String,
    /// Its command line, its program's name first
    pub args: Vec<String>,
    /// It sees the system's own root folder (it is in no sandbox)
    pub host_root: bool,
    /// Its program is the system's file at that path, root's (not a file of
    /// a sandbox that has the same path)
    pub host_program: bool,
}

impl Process {
    /// A process of that account, if it is one
    pub fn read(pid: u32, uid: u32) -> Option<Process> {
        use std::os::unix::fs::MetadataExt;
        let dir = PathBuf::from(format!("/proc/{pid}"));
        if std::fs::metadata(&dir).ok()?.uid() != uid {
            return None;
        }
        let exe = std::fs::read_link(dir.join("exe")).ok().map(|exe| {
            // A program removed or replaced while running
            let text = exe.to_string_lossy();
            match text.strip_suffix(" (deleted)") {
                Some(path) => PathBuf::from(path),
                None => exe,
            }
        });
        // (through the link: the file itself, in the process's own mount
        // namespace)
        let exe_owner = std::fs::metadata(dir.join("exe")).ok().map(|m| m.uid());
        let same = |a: std::io::Result<std::fs::Metadata>,
                    b: std::io::Result<std::fs::Metadata>| {
            matches!((a, b), (Ok(a), Ok(b)) if a.dev() == b.dev() && a.ino() == b.ino())
        };
        let host_root = same(std::fs::metadata(dir.join("root")), std::fs::metadata("/"));
        let host_program = exe_owner == Some(0)
            && exe.as_ref().is_some_and(|exe| {
                exe.is_absolute()
                    && same(std::fs::metadata(exe), std::fs::metadata(dir.join("exe")))
            });
        let cgroup = std::fs::read_to_string(dir.join("cgroup")).unwrap_or_default();
        let args = std::fs::read(dir.join("cmdline"))
            .map(|bytes| {
                bytes
                    .split(|b| *b == 0)
                    .filter(|arg| !arg.is_empty())
                    .map(|arg| String::from_utf8_lossy(arg).into_owned())
                    .collect()
            })
            .unwrap_or_default();
        Some(Process {
            pid,
            exe,
            exe_owner,
            cgroup,
            args,
            host_root,
            host_program,
        })
    }

    /// Where a file one of its arguments names is, as the process sees it
    /// (relative to its current folder, in its own mount namespace)
    pub fn place(&self, file: &str) -> Place {
        use std::os::unix::fs::MetadataExt;
        let dir = PathBuf::from(format!("/proc/{}", self.pid));
        let (seen, real) = match file.strip_prefix('/') {
            Some(inside) => (PathBuf::from(file), dir.join("root").join(inside)),
            None => match std::fs::read_link(dir.join("cwd")) {
                Ok(cwd) => (cwd.join(file), dir.join("cwd").join(file)),
                Err(_) => return Place::Missing,
            },
        };
        if is_downloaded(&seen) {
            return Place::Theirs;
        }
        match std::fs::metadata(real) {
            Ok(metadata) if metadata.uid() != 0 => Place::Theirs,
            Ok(_) => Place::System,
            Err(_) => Place::Missing,
        }
    }
}

/// The processes of an account
pub fn processes(uid: u32) -> Vec<Process> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| Process::read(entry.file_name().to_str()?.parse().ok()?, uid))
        .collect()
}

/// True for a program a child must not run: one in a place it can write to
pub fn is_downloaded(program: &Path) -> bool {
    let path = program.to_string_lossy();
    WRITABLE_DIRS.iter().any(|dir| path.starts_with(dir))
}

/// The Flatpak app id of a process, from its control group
/// (".../app-flatpak-org.example.App-1234.scope")
pub fn flatpak_of(cgroup: &str) -> Option<String> {
    let scope = cgroup.lines().find_map(|line| {
        line.rsplit('/')
            .find(|part| part.starts_with("app-flatpak-") && part.ends_with(".scope"))
    })?;
    let rest = scope.strip_prefix("app-flatpak-")?.strip_suffix(".scope")?;
    let (id, number) = rest.rsplit_once('-')?;
    number
        .chars()
        .all(|c| c.is_ascii_digit())
        .then(|| id.replace("\\x2d", "-"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::app;
    use super::*;

    #[test]
    fn flatpak_scope() {
        assert_eq!(
            flatpak_of(
                "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-com.discordapp.Discord-12345.scope\n"
            ),
            Some("com.discordapp.Discord".to_owned())
        );
        assert_eq!(
            flatpak_of(
                "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-org.foo\\x2dbar.App-7.scope"
            ),
            Some("org.foo-bar.App".to_owned())
        );
        assert_eq!(
            flatpak_of("0::/user.slice/user-1001.slice/session-3.scope"),
            None
        );
    }

    fn process(exe: Option<&str>, owner: u32, cgroup: &str, args: &[&str]) -> Process {
        Process {
            pid: 1,
            exe: exe.map(PathBuf::from),
            exe_owner: exe.map(|_| owner),
            cgroup: cgroup.to_owned(),
            args: args.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        }
    }

    /// Files as the tests see them: the child's under /var/home, the
    /// system's under /usr, nothing else
    fn place(file: &str) -> Place {
        if file.starts_with("/var/home/") || !file.starts_with('/') {
            Place::Theirs
        } else if file.starts_with("/usr/") {
            Place::System
        } else {
            Place::Missing
        }
    }

    #[test]
    fn stops_kde_connect_only_without_a_phone() {
        let apps = [app("files", None, Some("/usr/bin/cosmic-files"))];
        let allowed: BTreeSet<String> = ["files".to_owned()].into();
        let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
        let daemon = process(Some("/usr/bin/kdeconnectd"), 0, session, &["kdeconnectd"]);
        let files = process(Some("/usr/bin/cosmic-files"), 0, session, &["cosmic-files"]);
        assert_eq!(Policy::new(&apps, &allowed).check(&daemon, &place), None);
        let policy = Policy::new(&apps, &allowed).without_phone();
        assert_eq!(
            policy.check(&daemon, &place),
            Some(Stop::App("KDE Connect".to_owned()))
        );
        assert_eq!(policy.check(&files, &place), None);
    }

    /// Applications not validated: only the apps of the child's own Flatpak
    /// installation wait for a parent (a downloaded program runs)
    #[test]
    fn own_installation_waits_for_a_parent() {
        let apps = [app("discord", Some("com.discordapp.Discord"), None)];
        let scope = |id: &str| {
            format!(
                "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-{id}-42.scope\n"
            )
        };
        let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
        let system = BTreeSet::from(["com.discordapp.Discord".to_owned()]);
        let policy = Policy::own_only(&system, &BTreeSet::new());
        let check = |exe: &str, owner: u32, cgroup: &str| {
            policy.check(&process(Some(exe), owner, cgroup, &[]), &place)
        };
        assert_eq!(
            check("/app/bin/discord", 0, &scope("com.discordapp.Discord")),
            None
        );
        assert_eq!(check("/usr/bin/cosmic-term", 0, session), None);
        assert_eq!(check("/var/home/lea/Downloads/run", 1001, session), None);
        let game = process(Some("/app/bin/game"), 0, &scope("com.example.Game"), &[]);
        assert_eq!(
            policy.check(&game, &place),
            Some(Stop::App("Game".to_owned()))
        );
        // What the child asks a parent for: the Flatpak's main launcher
        assert_eq!(policy.launcher(&game), Some("com.example.Game".to_owned()));
        // Allowed by a parent (a request answered, or ticked)
        let allowed = BTreeSet::from(["com.example.Game".to_owned()]);
        for policy in [
            Policy::own_only(&system, &allowed),
            Policy::new(&apps, &allowed),
        ] {
            assert_eq!(policy.check(&game, &place), None);
        }
    }

    #[test]
    fn policy() {
        let apps = [
            app("firefox", Some("org.mozilla.firefox"), None),
            app("discord", Some("com.discordapp.Discord"), None),
            app("term", None, Some("/usr/bin/cosmic-term")),
            app("files", None, Some("/usr/bin/cosmic-files")),
            app("shell", None, Some("/usr/bin/bash")),
        ];
        let allowed: BTreeSet<String> =
            ["firefox", "files"].iter().map(|s| s.to_string()).collect();
        let policy = Policy::new(&apps, &allowed);
        let scope = |id: &str| {
            format!(
                "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-{id}-42.scope\n"
            )
        };
        let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
        let check = |exe: Option<&str>, owner: u32, cgroup: &str, args: &[&str]| {
            policy.check(&process(exe, owner, cgroup, args), &place)
        };
        assert_eq!(
            check(
                Some("/app/lib/firefox/firefox"),
                0,
                &scope("org.mozilla.firefox"),
                &[]
            ),
            None
        );
        assert_eq!(
            check(
                Some("/app/discord/Discord"),
                0,
                &scope("com.discordapp.Discord"),
                &[]
            ),
            Some(Stop::App("DISCORD".to_owned()))
        );
        // What the child can ask a parent for: the launcher
        let discord = process(
            Some("/app/discord/Discord"),
            0,
            &scope("com.discordapp.Discord"),
            &[],
        );
        assert_eq!(policy.launcher(&discord).as_deref(), Some("discord"));
        let term = process(Some("/usr/bin/cosmic-term"), 0, session, &[]);
        assert_eq!(policy.launcher(&term).as_deref(), Some("term"));
        // Not in the list (installed later, or for the child alone): its id
        // as its launcher, the id's last word as its name
        let tor = process(None, 0, &scope("org.torproject.torbrowser-launcher"), &[]);
        assert_eq!(
            policy.launcher(&tor).as_deref(),
            Some("org.torproject.torbrowser-launcher")
        );
        assert_eq!(
            check(None, 0, &scope("org.torproject.torbrowser-launcher"), &[]),
            Some(Stop::App("Torbrowser-launcher".to_owned()))
        );
        // In a control group named as an allowed Flatpak's, but outside any
        // sandbox, or a program of the system: checked as any other
        let outside = |exe: &str, host_root: bool, host_program: bool| {
            let process = Process {
                host_root,
                host_program,
                ..process(Some(exe), 0, &scope("org.mozilla.firefox"), &[])
            };
            policy.check(&process, &place)
        };
        let term = Some(Stop::App("TERM".to_owned()));
        assert_eq!(outside("/usr/bin/cosmic-term", true, true), term);
        assert_eq!(outside("/usr/bin/cosmic-term", false, true), term);
        assert_eq!(outside("/usr/bin/cosmic-term", true, false), term);
        assert_eq!(outside("/usr/bin/cosmic-files", true, true), None);
        // Flatpak's own helpers there (bwrap) are the system's, and run
        assert_eq!(outside("/usr/bin/bwrap", false, true), None);
        // A game of an allowed Flatpak, in the child's files, and a script
        // inside an allowed Flatpak
        assert_eq!(
            check(
                Some("/var/home/lea/.var/app/org.mozilla.firefox/x"),
                1001,
                &scope("org.mozilla.firefox"),
                &[]
            ),
            None
        );
        assert_eq!(
            check(
                Some("/usr/bin/python3"),
                0,
                &scope("org.mozilla.firefox"),
                &["python3", "-c", "1"]
            ),
            None
        );
        assert_eq!(
            check(Some("/usr/bin/cosmic-term"), 0, session, &[]),
            Some(Stop::App("TERM".to_owned()))
        );
        assert_eq!(check(Some("/usr/bin/cosmic-files"), 0, session, &[]), None);
        assert_eq!(check(Some("/usr/bin/bash"), 0, session, &["bash"]), None);
        assert_eq!(
            check(
                Some("/var/home/lea/Downloads/tor-browser/Browser/firefox"),
                1001,
                session,
                &[]
            ),
            Some(Stop::Downloaded("firefox".to_owned()))
        );
        assert_eq!(check(None, 0, session, &[]), None);
        // A program of a container: a path of the system, a file of the child
        assert_eq!(
            check(Some("/usr/bin/torbrowser"), 1001, session, &["torbrowser"]),
            Some(Stop::Downloaded("torbrowser".to_owned()))
        );
        assert_eq!(
            check(Some("/usr/bin/bash"), 524288, session, &["bash"]),
            Some(Stop::Downloaded("bash".to_owned()))
        );
    }

    #[test]
    fn scripts() {
        let policy = Policy::default();
        let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
        let check =
            |exe: &str, args: &[&str]| policy.check(&process(Some(exe), 0, session, args), &place);
        let downloaded = |name: &str| Some(Stop::Downloaded(name.to_owned()));
        let code = |name: &str| Some(Stop::Code(name.to_owned()));
        // Scripts of the child: as an argument, or started at once (the
        // kernel gives the script to its interpreter)
        assert_eq!(
            check(
                "/usr/bin/python3.14",
                &["python3", "/var/home/lea/Downloads/jeu.py"]
            ),
            downloaded("jeu.py")
        );
        assert_eq!(
            check("/usr/bin/bash", &["/bin/bash", "./jeu.sh"]),
            downloaded("jeu.sh")
        );
        assert_eq!(
            check(
                "/usr/bin/bash",
                &["bash", "-e", "-o", "pipefail", "/var/home/lea/x.sh"]
            ),
            downloaded("x.sh")
        );
        assert_eq!(
            check("/usr/bin/perl", &["perl", "-w", "/var/home/lea/x.pl"]),
            downloaded("x.pl")
        );
        assert_eq!(
            check(
                "/usr/bin/node",
                &["node", "--require", "/usr/lib/x.js", "/var/home/lea/x.js"]
            ),
            downloaded("x.js")
        );
        assert_eq!(
            check(
                "/usr/bin/java",
                &["java", "-jar", "/var/home/lea/Minecraft.jar"]
            ),
            downloaded("Minecraft.jar")
        );
        // The system's loader starting a downloaded program
        assert_eq!(
            check(
                "/usr/lib64/ld-linux-x86-64.so.2",
                &["/lib64/ld-linux-x86-64.so.2", "/var/home/lea/Downloads/jeu"]
            ),
            downloaded("jeu")
        );
        assert_eq!(
            check(
                "/usr/lib64/ld-linux-x86-64.so.2",
                &[
                    "ld.so",
                    "--library-path",
                    "/var/home/lea/lib",
                    "/usr/bin/true"
                ]
            ),
            None
        );
        // Scripts of the system run, whatever their options (Fedora's
        // shebangs: -sP, -Es)
        assert_eq!(
            check(
                "/usr/bin/python3",
                &[
                    "/usr/bin/python3",
                    "-sP",
                    "/usr/bin/input-remapper-control",
                    "--command",
                    "autoload"
                ]
            ),
            None
        );
        assert_eq!(
            check(
                "/usr/bin/python3",
                &["/usr/bin/python3", "-Es", "/usr/bin/firewall-config"]
            ),
            None
        );
        assert_eq!(
            check("/usr/bin/python3", &["python3", "-I", "/usr/lib/x.py"]),
            None
        );
        assert_eq!(
            check(
                "/usr/bin/sh",
                &["sh", "/usr/bin/xdg-open", "https://example.com"]
            ),
            None
        );
        // A shell's own commands, and an interactive shell
        assert_eq!(
            check(
                "/usr/bin/bash",
                &["bash", "-c", "python3 /var/home/lea/x.py"]
            ),
            None
        );
        assert_eq!(check("/usr/bin/bash", &["bash", "-ec", "true"]), None);
        assert_eq!(check("/usr/bin/bash", &["-bash"]), None);
        assert_eq!(
            check("/usr/bin/bash", &["bash", "-s", "/var/home/lea/x"]),
            None
        );
        // Code that is not a script of the system
        assert_eq!(check("/usr/bin/python3", &["python3"]), code("python3"));
        assert_eq!(
            check("/usr/bin/python3", &["python3", "-c", "import os"]),
            code("python3")
        );
        assert_eq!(
            check("/usr/bin/python3", &["python3", "-Sc", "import os"]),
            code("python3")
        );
        assert_eq!(
            check("/usr/bin/python3", &["python3", "-m", "game"]),
            code("python3")
        );
        assert_eq!(
            check("/usr/bin/python3", &["python3", "-"]),
            code("python3")
        );
        assert_eq!(
            check("/usr/bin/perl", &["perl", "-e", "print 1"]),
            code("perl")
        );
        assert_eq!(check("/usr/bin/node", &["node", "-e", "1"]), code("node"));
        // (a class of its own; here, a name is a file of the child)
        assert!(check("/usr/bin/java", &["java", "-cp", "/var/home/lea", "Game"]).is_some());
        assert_eq!(
            check("/usr/bin/python3", &["python3", "/nonexistent/x.py"]),
            code("python3")
        );
        // Not an interpreter
        assert_eq!(
            check(
                "/usr/bin/cosmic-files",
                &["cosmic-files", "/var/home/lea/x.py"]
            ),
            None
        );
    }

    #[test]
    fn interpreters() {
        let kind = |p: &str| interpreter(Path::new(p));
        assert_eq!(kind("/usr/bin/python3.14"), Some(Interpreter::Code));
        assert_eq!(kind("/usr/bin/perl5.40.2"), Some(Interpreter::Code));
        assert_eq!(kind("/usr/bin/lua5.4"), Some(Interpreter::Code));
        assert_eq!(
            kind("/usr/lib/jvm/java-21/bin/java"),
            Some(Interpreter::Code)
        );
        assert_eq!(kind("/usr/bin/bash"), Some(Interpreter::Shell));
        assert_eq!(kind("/usr/bin/sh"), Some(Interpreter::Shell));
        assert_eq!(
            kind("/usr/lib64/ld-linux-x86-64.so.2"),
            Some(Interpreter::Loader)
        );
        assert_eq!(
            kind("/usr/lib/ld-linux-aarch64.so.1"),
            Some(Interpreter::Loader)
        );
        assert_eq!(kind("/usr/bin/cosmic-term"), None);
        assert_eq!(kind("/usr/bin/pythonista"), None);
        assert_eq!(kind("/usr/bin/shotwell"), None);
    }

    #[test]
    fn downloaded() {
        assert!(is_downloaded(Path::new(
            "/var/home/lea/Downloads/tor-browser/firefox"
        )));
        assert!(is_downloaded(Path::new("/tmp/.mount_torbrXYZ/AppRun")));
        assert!(!is_downloaded(Path::new("/usr/bin/cosmic-term")));
        assert!(!is_downloaded(Path::new("/app/bin/discord")));
    }
}
