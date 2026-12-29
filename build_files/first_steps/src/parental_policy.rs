// Parental controls: what a child whose applications are validated may
// run, and what the service stops (parental_watch.rs): the applications
// not allowed, the downloaded programs, the scripts that are not the
// system's, the programs that load a file of the child's (parental_loads.rs)
// and those of containers. For the other children, only the apps installed
// for them alone, until a parent allows them. A process is read from /proc.
// For an interpreter (a shell, Python, the loader...), what counts is the
// file its command line runs.

use super::*;
use std::path::Component;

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
    /// What the programs load is not looked at (see [`Policy::with_loads_of`])
    loads_anything: bool,
    /// A terminal is allowed: the child types commands that nothing here
    /// judges, so its variables and its editor are its own business
    terminal: bool,
}

/// Why a process of a child is stopped
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stop {
    /// An application not allowed: its name
    App(String),
    /// A downloaded program: its file name (or its script's, that of the
    /// program the system's loader was asked to run, or of what a program of
    /// the system loads)
    Downloaded(String),
    /// An interpreter (Python, Perl, Node...) running code that is not a
    /// script of the system: typed in, read from its input, or a module. Or
    /// what runs any code (WORKSHOP). Its name
    Code(String),
    /// A browser that runs without its rules (parental_browsers.rs): its name
    Browser(String),
}

impl Policy {
    pub fn new(apps: &[App], allowed: &BTreeSet<String>) -> Policy {
        let mut policy = Policy {
            terminal: terminal_allowed(apps, allowed),
            ..Policy::default()
        };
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

    /// The same for a session that opened under other rules (`usual`): its
    /// programs may load the child's files if those let them. The desktop
    /// itself, which already did, would be stopped otherwise.
    pub fn with_loads_of(mut self, usual: &Policy) -> Policy {
        self.loads_anything = usual.only_flatpaks || usual.terminal;
        self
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
            return Some(self.not_allowed(exe));
        }
        let theirs = |file: &&str| matches!(place(file), Place::Theirs | Place::Input);
        let loaded = |file: &str| Some(Stop::Downloaded(file_name(Path::new(file))));
        if !(self.terminal || self.loads_anything)
            && let Some(file) = process.loads.iter().map(String::as_str).find(theirs)
        {
            return loaded(file);
        }
        // What an interpreter or the system's loader runs
        let kind = interpreter(exe)?;
        if kind == Interpreter::Workshop {
            // (listed: a parent allowed it, or it would have stopped above)
            let allowed = self.terminal || self.names.contains_key(&*exe.to_string_lossy());
            return (!allowed).then(|| Stop::Code(file_name(exe)));
        }
        if kind == Interpreter::Tool {
            return tool_files(base_name(exe)?, &process.args)
                .into_iter()
                .find_map(|file| match place(file) {
                    // (its input is what the child gives it)
                    _ if file == "-" => Some(Stop::Code(file_name(exe))),
                    Place::Input => Some(Stop::Code(file_name(exe))),
                    Place::Theirs => Some(Stop::Downloaded(file_name(Path::new(file)))),
                    Place::System | Place::Missing => None,
                });
        }
        match (kind, script(exe, &process.args)) {
            (_, Script::File(file)) => match place(file) {
                Place::Theirs => loaded(file),
                Place::System => match option_files(exe, &process.args, file)
                    .iter()
                    .find(|file| theirs(file))
                {
                    Some(option) => loaded(option),
                    None if kind == Interpreter::Loader => self.through_loader(Path::new(file)),
                    None => None,
                },
                // Not a file: a class name (Java), a module of its own, or
                // its input
                Place::Missing | Place::Input if kind == Interpreter::Code => {
                    Some(Stop::Code(file_name(exe)))
                }
                Place::Missing | Place::Input => None,
            },
            // Code typed in, read from the input, a module (which Python
            // also looks for in the current folder), or an interactive
            // interpreter
            (Interpreter::Code, _) => Some(Stop::Code(file_name(exe))),
            // A shell's own commands: each program they start is checked
            (_, _) => None,
        }
    }

    fn not_allowed(&self, program: &Path) -> Stop {
        let key = program.to_string_lossy().into_owned();
        Stop::App(self.names.get(&key).cloned().unwrap_or(key))
    }

    /// A program of the system started by its loader, which would hide it: an
    /// interpreter, or an application not allowed, by any of its paths
    fn through_loader(&self, program: &Path) -> Option<Stop> {
        let same = |other: &&PathBuf| other.file_name() == program.file_name();
        match self.programs.iter().find(same) {
            Some(program) => Some(self.not_allowed(program)),
            None => interpreter(program).map(|_| Stop::Code(file_name(program))),
        }
    }
}

/// The files that an interpreter's options name, before its script: every
/// path, and what an option takes code from, whatever its name
fn option_files<'a>(program: &Path, args: &'a [String], script: &str) -> Vec<&'a str> {
    let kind = interpreter(program).unwrap_or(Interpreter::Code);
    let loads = options(kind, base_name(program).unwrap_or_default()).loads;
    let words = args.iter().skip(1).map(String::as_str);
    let words: Vec<&str> = words.take_while(|word| *word != script).collect();
    let mut found = Vec::new();
    for (place, word) in words.iter().enumerate() {
        let value = if loads.contains(word) {
            words.get(place + 1).copied()
        } else {
            // (-Ilib, --include-path=lib)
            let value = loads.iter().find_map(|option| word.strip_prefix(option));
            value.map(|value| value.trim_start_matches('='))
        };
        if let Some(value) = value {
            let parts = value.split([':', ';', ',', ' ']);
            found.extend(parts.map(|part| if part.is_empty() { "." } else { part }));
        }
        // (a property of Java that names no code: its temporary folder)
        if word.starts_with("-D") && !word.contains("path") {
            continue;
        }
        found.extend(word.split([':', ';', '=', ',']).filter_map(|part| {
            let slash = part.find('/')?;
            // (-I/a, -I./a)
            let start = part[..slash].trim_end_matches('.').len();
            Some(if part.starts_with('-') {
                &part[start..]
            } else {
                part
            })
        }));
    }
    found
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
    /// What the process is given to read (/dev/stdin), not a file by itself
    Input,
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
    /// A text tool whose commands can come from a file, and start programs:
    /// those of the child's folders are stopped, not the ones typed on its
    /// command line (the system's scripts use it so)
    Tool,
    /// What someone who programs uses, which runs any code: nothing in a
    /// session needs it
    Workshop,
}

const SHELLS: &[&str] = &[
    "sh", "bash", "dash", "ash", "zsh", "ksh", "mksh", "fish", "tcsh", "csh",
];
const CODE: &[&str] = &[
    "python", "perl", "ruby", "node", "nodejs", "lua", "luajit", "php", "tclsh", "wish", "java",
    "gjs", "guile", "julia", "Rscript", "expect",
];
const TOOLS: &[&str] = &["awk", "gawk", "mawk", "nawk", "sed", "m4"];
const WORKSHOP: &[&str] = &[
    "vi", "vim", "nvim", "gvim", "view", "ex", "rvim", "rview", "vimdiff", "emacs", "make",
    "gmake", "gdb",
];

/// A program's file name without its version (python3.14, perl5.40.2 and
/// lua5.4 are python, perl and lua)
pub(super) fn base_name(program: &Path) -> Option<&str> {
    let name = program.file_name()?.to_str()?;
    if TOOLS.contains(&name) {
        return Some(name);
    }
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
    } else if TOOLS.contains(&base) {
        Some(Interpreter::Tool)
    } else if WORKSHOP.contains(&base) || base.starts_with("emacs-") {
        Some(Interpreter::Workshop)
    } else {
        None
    }
}

/// The files a text tool (TOOLS) takes its commands from (awk also loads
/// libraries)
fn tool_files<'a>(tool: &str, args: &'a [String]) -> Vec<&'a str> {
    // Its options with a file of commands, and those with another value,
    // which can be part of the same word (-nf file, -ffile)
    let (files, values, long) = match tool {
        "sed" => ("f", "el", &["file"][..]),
        "m4" => ("", "BDFHILNRTUlot", &[][..]),
        _ => ("fEil", "FveW", &["file", "exec", "include", "load"][..]),
    };
    let mut found = Vec::new();
    let mut words = args.iter().skip(1).map(String::as_str);
    while let Some(word) = words.next() {
        if word == "--" {
            if tool == "m4" {
                found.extend(words);
            }
            break;
        }
        if let Some(option) = word.strip_prefix("--") {
            let (name, value) = match option.split_once('=') {
                Some((name, value)) => (name, Some(value)),
                None => (option, None),
            };
            // (a long option can be cut short, down to one letter)
            if long.iter().any(|known| known.starts_with(name)) {
                found.extend(value.or_else(|| words.next()));
            }
            continue;
        }
        let Some(letters) = word.strip_prefix('-').filter(|letters| !letters.is_empty()) else {
            match tool {
                "m4" => found.push(word),
                // (sed reads the options that come later too)
                "sed" => {}
                _ => break,
            }
            continue;
        };
        for (at, letter) in letters.char_indices() {
            let rest = &letters[at + letter.len_utf8()..];
            let mut value = || {
                Some(rest)
                    .filter(|rest| !rest.is_empty())
                    .or_else(|| words.next())
            };
            if files.contains(letter) {
                found.extend(value());
                break;
            }
            if values.contains(letter) {
                // awk's "-W exec" is another way to write -E
                let option = value();
                if letter == 'W' && option.is_some_and(|option| option.starts_with('e')) {
                    match option.and_then(|option| option.split_once('=')) {
                        Some((_, file)) => found.push(file),
                        None => found.extend(words.next()),
                    }
                }
                break;
            }
            // (what follows sed's -i is the end of the copy's name)
            if tool == "sed" && letter == 'i' {
                break;
            }
        }
    }
    // (m4 without a file reads its input)
    if tool == "m4" && found.is_empty() {
        found.push("-");
    }
    found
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
    /// Among those with a value, followed by files or folders of code
    loads: &'static [&'static str],
}

fn options(kind: Interpreter, base: &str) -> Options {
    let none = Options {
        with_value: &[],
        inline: &[],
        inline_letters: &[],
        file: &[],
        loads: &[],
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
            loads: &["--library-path", "--audit", "--preload"],
            ..none
        },
        (_, "python") => Options {
            with_value: &["-X", "-W", "-Q", "--check-hash-based-pycs"],
            inline_letters: &['c', 'm'],
            ..none
        },
        // (-I, -M and -m: a module of its own)
        (_, "perl") => Options {
            inline_letters: &['e', 'E', 'I', 'M', 'm'],
            ..none
        },
        (_, "ruby") => Options {
            with_value: &["-I", "-r", "-C"],
            loads: &["-I"],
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
            loads: &["-r", "--require", "--import", "--loader"],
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
            loads: &["-cp", "-classpath", "--class-path", "-p", "--module-path"],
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
            loads: &["-I", "--include-path"],
            ..none
        },
        (_, "guile") => Options {
            with_value: &["-L", "-C", "-x", "-l", "-e"],
            loads: &["-L", "-C", "-l"],
            inline: &["-c"],
            file: &["-s"],
            ..none
        },
        (_, "expect") => Options {
            inline: &["-c"],
            file: &["-f"],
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
    /// What it takes code from besides its command line (parental_loads.rs)
    pub loads: Vec<String>,
}

impl Process {
    /// A process of that account, if it is one
    pub fn read(pid: u32, uid: u32) -> Option<Process> {
        use std::os::unix::fs::MetadataExt;
        let dir = crate::host::file(&format!("/proc/{pid}"));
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
        let host_root = same(
            std::fs::metadata(dir.join("root")),
            std::fs::metadata(crate::host::file("/")),
        );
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
        let mut process = Process {
            pid,
            exe,
            exe_owner,
            cgroup,
            args,
            host_root,
            host_program,
            loads: Vec::new(),
        };
        // (not for what runs in a sandbox: its files are its own)
        if host_root || host_program {
            process.loads = loads::loads(&process);
        }
        Some(process)
    }

    /// A file as the process names it: its whole path, and how to reach it
    /// from here (in the process's own mount namespace)
    pub(super) fn real(&self, file: &str) -> Option<(PathBuf, PathBuf)> {
        let dir = crate::host::file(&format!("/proc/{}", self.pid));
        match file.strip_prefix('/') {
            Some(inside) => Some((PathBuf::from(file), dir.join("root").join(inside))),
            None => {
                let cwd = std::fs::read_link(dir.join("cwd")).ok()?;
                Some((cwd.join(file), dir.join("cwd").join(file)))
            }
        }
    }

    /// Where a file one of its arguments names is, as the process sees it
    /// (relative to its current folder, in its own mount namespace)
    pub fn place(&self, file: &str) -> Place {
        use std::os::unix::fs::MetadataExt;
        let Some((seen, real)) = self.real(file) else {
            return Place::Missing;
        };
        let seen = without_dots(&seen);
        // (/proc/self/cwd/..., another way to name any file)
        if is_downloaded(&seen) || seen.starts_with("/proc") {
            return Place::Theirs;
        }
        if seen.starts_with("/dev") {
            return Place::Input;
        }
        match std::fs::metadata(real) {
            Ok(metadata) if metadata.uid() != 0 => Place::Theirs,
            Ok(_) => Place::System,
            Err(_) => Place::Missing,
        }
    }
}

/// A path without its "." and ".."
fn without_dots(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                plain.pop();
            }
            Component::CurDir => {}
            part => plain.push(part),
        }
    }
    plain
}

/// The processes of an account
pub fn processes(uid: u32) -> Vec<Process> {
    let Ok(entries) = std::fs::read_dir(crate::host::file("/proc")) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| Process::read(entry.file_name().to_str()?.parse().ok()?, uid))
        .collect()
}

/// True for a program a child must not run: one in a place it can write to
pub fn is_downloaded(program: &Path) -> bool {
    WRITABLE_DIRS.iter().any(|dir| program.starts_with(dir))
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
#[path = "parental_policy_tests.rs"]
mod tests;
