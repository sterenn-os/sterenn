// Parental controls: the applications a parent can allow or block for a
// child account ("Apps validated by a parent"), shared by the app
// (the list to tick), the agent (hides blocked apps from the child's
// launcher) and the service (stops blocked apps and downloaded programs).
//
// An application is a launcher (.desktop file) of the system or of a system
// Flatpak, named by its id (the file name without ".desktop").

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

// What a child may run, and what must stop
#[path = "parental_policy.rs"]
mod policy;
pub use policy::{
    Interpreter, Place, Policy, Process, Script, Stop, flatpak_of, interpreter, is_downloaded,
    processes, script,
};
// The code that a program takes from the child's files by itself
#[path = "parental_loads.rs"]
mod loads;
pub use loads::environment;

/// Where the launchers of installed applications are, in order of precedence
pub const APP_DIRS: &[&str] = &[
    "/var/lib/flatpak/exports/share/applications",
    "/usr/local/share/applications",
    "/usr/share/applications",
];

/// Launchers never listed: the parental controls themselves (the child asks
/// for more time with them)
const NEVER_LISTED: &[&str] = &[
    "io.github.sterenn_os.ParentalControls",
    "io.github.sterenn_os.ParentalControls.MoreTime",
    "io.github.sterenn_os.ParentalControlsAgent",
];

/// ... nor the first steps tour, which is a child's own (its picture, its
/// wallpaper, its rules said simply, see tour_child.rs), and its explorer's
/// missions (missions.rs): they stay in its applications whatever a parent
/// ticks
const ALWAYS_SHOWN: &[&str] = &[
    "io.github.sterenn_os.FirstSteps",
    "io.github.sterenn_os.Missions",
];

/// Categories left unticked when a parent turns the option on (the rest of
/// the applications installed then are ticked)
const NOT_TICKED_FIRST: &[&str] = &["TerminalEmulator", "System", "Development", "Network"];
/// ... except these (a browser is in "Network")
const TICKED_FIRST: &[&str] = &["WebBrowser", "Office", "Education", "Graphics", "Game"];
/// ... and Downloads, ticked like the browser: it reaches nothing more
/// (same account, same web filter)
const TICKED_FIRST_IDS: &[&str] = &["io.github.sterenn_os.Downloads"];

/// Where a child must not run programs from: whatever it can write to
/// (downloads, AppImages, programs it copied or built)
pub const WRITABLE_DIRS: &[&str] = &[
    "/home/",
    "/var/home/",
    "/tmp/",
    "/var/tmp/",
    "/dev/shm/",
    "/run/user/",
    "/run/media/",
    "/media/",
    "/mnt/",
    "/var/mnt/",
];

#[derive(Clone, Debug, PartialEq)]
pub struct App {
    /// Launcher id: org.mozilla.firefox, com.system76.CosmicTerm...
    pub id: String,
    /// Name in the system's language
    pub name: String,
    /// Description, in the system's language (may be empty)
    pub comment: String,
    pub icon: String,
    /// The Flatpak app id, for a Flatpak
    pub flatpak: Option<String>,
    /// The program it starts (full path), for an app of the system
    pub program: Option<PathBuf>,
    pub categories: Vec<String>,
}

impl App {
    /// Whether a window's Wayland app id is this application's: its
    /// launcher id (org.mozilla.firefox), its Flatpak id, or its program's
    /// name (steam), whatever the case
    pub fn matches(&self, app_id: &str) -> bool {
        let app_id = app_id.to_lowercase();
        let id = self.id.to_lowercase();
        id == app_id
            || id.rsplit('.').next() == Some(app_id.as_str())
            || self
                .flatpak
                .as_deref()
                .is_some_and(|f| f.eq_ignore_ascii_case(&app_id))
            || self
                .program
                .as_deref()
                .and_then(|p| p.file_name())
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case(&app_id))
    }

    /// Ticked by default when a parent turns the option on, or for a new
    /// child account
    pub fn ticked_first(&self) -> bool {
        let has = |list: &[&str]| self.categories.iter().any(|c| list.contains(&c.as_str()));
        TICKED_FIRST_IDS.contains(&self.id.as_str()) || has(TICKED_FIRST) || !has(NOT_TICKED_FIRST)
    }

    /// A terminal: the commands typed in it run whatever the rules of the
    /// applications (a parent is warned before ticking one)
    pub fn is_terminal(&self) -> bool {
        self.categories.iter().any(|c| c == "TerminalEmulator")
    }
}

/// Whether a terminal is among the applications allowed
pub fn terminal_allowed(apps: &[App], allowed: &BTreeSet<String>) -> bool {
    apps.iter()
        .any(|app| app.is_terminal() && allowed.contains(&app.id))
}

/// The value of a key of the [Desktop Entry] group, in the language asked
/// (fr_CH, then fr, then no language)
pub fn entry_value(entries: &BTreeMap<String, String>, key: &str, lang: &str) -> Option<String> {
    let base = lang.split(['.', '@']).next().unwrap_or("");
    let short = base.split('_').next().unwrap_or("");
    [
        format!("{key}[{base}]"),
        format!("{key}[{short}]"),
        key.to_owned(),
    ]
    .iter()
    .filter(|k| !k.contains("[]"))
    .find_map(|k| entries.get(k).cloned())
}

/// The [Desktop Entry] group of a launcher
pub fn read_entry(path: &Path) -> Option<BTreeMap<String, String>> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut entries = BTreeMap::new();
    let mut in_entry = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry || line.starts_with('#') {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            entries
                .entry(key.trim().to_owned())
                .or_insert_with(|| value.trim().to_owned());
        }
    }
    Some(entries)
}

/// The program a launcher's Exec line starts, as a full path
fn program(exec: &str) -> Option<PathBuf> {
    let mut words = exec.split_whitespace().filter(|w| !w.contains('='));
    let mut first = words.next()?.trim_matches('"');
    if first.ends_with("/env") || first == "env" {
        first = words.next()?.trim_matches('"');
    }
    let path = if first.starts_with('/') {
        PathBuf::from(first)
    } else {
        ["/usr/bin", "/usr/sbin", "/usr/local/bin"]
            .iter()
            .map(|dir| Path::new(dir).join(first))
            .find(|p| p.exists())?
    };
    Some(std::fs::canonicalize(&path).unwrap_or(path))
}

/// The applications a parent can allow or block, by name
pub fn installed(lang: &str) -> Vec<App> {
    let dirs: Vec<PathBuf> = APP_DIRS.iter().map(|dir| crate::host::file(dir)).collect();
    installed_in(&dirs, lang)
}

/// The applications of these launcher folders, by name (the first folder
/// with an id wins)
pub fn installed_in(dirs: &[PathBuf], lang: &str) -> Vec<App> {
    launchers_in(dirs, lang, false)
}

/// Every application launcher of the system, also those not in the
/// applications list (NoDisplay, the parental controls themselves): the
/// names and icons of the windows a child had in front
pub fn launchers(lang: &str) -> Vec<App> {
    let dirs: Vec<PathBuf> = APP_DIRS.iter().map(|dir| crate::host::file(dir)).collect();
    launchers_in(&dirs, lang, true)
}

/// Whether a window's app id is one of the parental controls' own windows
/// (the child's "more time" request): not an application the child uses
pub fn is_own(app_id: &str) -> bool {
    NEVER_LISTED
        .iter()
        .any(|id| id.eq_ignore_ascii_case(app_id))
}

/// An app id's last word, as a name: "com.valvesoftware.Steam" is "Steam"
pub fn short_name(id: &str) -> String {
    let word = id.rsplit('.').next().unwrap_or(id);
    let mut letters = word.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Where the system's Flatpak apps are, each in a folder of its id
pub const FLATPAKS: &str = "/var/lib/flatpak/app";

/// The app ids of the system's Flatpak installation, with a launcher or not
pub fn system_flatpaks() -> BTreeSet<String> {
    std::fs::read_dir(crate::host::file(FLATPAKS))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

/// Where the service lists the apps of a child's own Flatpak installation
/// (parental_watch.rs), for the parents (who cannot read the child's folder)
pub fn own_flatpaks_path(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.own-flatpaks"))
}

/// The launcher (.desktop file) of an app, where the system keeps them
pub fn launcher_file(id: &str) -> Option<PathBuf> {
    APP_DIRS
        .iter()
        .map(|dir| crate::host::file(dir).join(format!("{id}.desktop")))
        .find(|path| path.is_file())
}

/// The apps installed for one child's account alone, with that account, as
/// the service listed them: their app id, a name made of it, a plain
/// symbol, no description. Those the system has too are left out.
pub fn own_flatpaks(known: &[App]) -> Vec<(String, App)> {
    let mut own = Vec::new();
    for path in crate::parental_files::list(&crate::parental_rules::state_dir()) {
        let Some(user) = path
            .file_name()
            .and_then(|name| name.to_str()?.strip_suffix(".own-flatpaks"))
            .filter(|user| crate::parental_rules::valid_user(user))
            .map(str::to_owned)
        else {
            continue;
        };
        let Ok(text) = crate::parental_files::read(&path) else {
            continue;
        };
        let ids: Vec<String> = serde_json::from_str(&text).unwrap_or_default();
        for id in ids {
            if crate::parental_rules::clean_app_id(&id).as_deref() != Some(id.as_str())
                || known
                    .iter()
                    .any(|app| app.flatpak.as_deref() == Some(id.as_str()))
            {
                continue;
            }
            own.push((
                user.clone(),
                App {
                    name: short_name(&id),
                    comment: String::new(),
                    // (its symbol is in the child's folder)
                    icon: "application-x-executable".to_owned(),
                    flatpak: Some(id.clone()),
                    program: None,
                    categories: Vec::new(),
                    id,
                },
            ));
        }
    }
    own.sort_by(|a, b| (&a.0, &a.1.name).cmp(&(&b.0, &b.1.name)));
    own
}

/// The launchers of these folders, by name (the first folder with an id
/// wins): those of the applications list, or `every` one
fn launchers_in(dirs: &[PathBuf], lang: &str, every: bool) -> Vec<App> {
    let mut apps: BTreeMap<String, App> = BTreeMap::new();
    for dir in dirs {
        let Ok(files) = std::fs::read_dir(dir) else {
            continue;
        };
        for file in files.flatten() {
            let path = file.path();
            let Some(id) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".desktop"))
                .map(str::to_owned)
            else {
                continue;
            };
            let listed =
                !NEVER_LISTED.contains(&id.as_str()) && !ALWAYS_SHOWN.contains(&id.as_str());
            if apps.contains_key(&id) || (!every && !listed) {
                continue;
            }
            let Some(entries) = read_entry(&path) else {
                continue;
            };
            let yes = |key: &str| entries.get(key).is_some_and(|v| v == "true");
            let shown_in_cosmic = entries
                .get("OnlyShowIn")
                .is_none_or(|v| v.split(';').any(|d| d == "COSMIC"))
                && !entries
                    .get("NotShowIn")
                    .is_some_and(|v| v.split(';').any(|d| d == "COSMIC"));
            if entries.get("Type").map(String::as_str) != Some("Application")
                || yes("Hidden")
                || (!every && (yes("NoDisplay") || !shown_in_cosmic))
            {
                continue;
            }
            let Some(name) = entry_value(&entries, "Name", lang) else {
                continue;
            };
            let comment = entry_value(&entries, "Comment", lang)
                .or_else(|| entry_value(&entries, "GenericName", lang))
                .unwrap_or_default();
            let flatpak = entries.get("X-Flatpak").cloned();
            let program = match &flatpak {
                Some(_) => None,
                None => entries.get("Exec").and_then(|exec| program(exec)),
            };
            apps.insert(
                id.clone(),
                App {
                    id,
                    name,
                    comment,
                    icon: entries.get("Icon").cloned().unwrap_or_default(),
                    flatpak,
                    program,
                    categories: entries
                        .get("Categories")
                        .map(|c| {
                            c.split(';')
                                .filter(|c| !c.is_empty())
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default(),
                },
            );
        }
    }
    let mut apps: Vec<App> = apps.into_values().collect();
    apps.sort_by_key(|app| crate::i18n::fold(&app.name));
    apps
}

/// The line that marks the launchers hiding an application from a child
const MARK: &str = "X-Sterenn-Parental=true";

/// Hides from a child's launcher the applications not allowed (None: all
/// shown), with launchers of the same id in its own applications
/// (~/.local/share/applications), which take precedence. Their ids
pub fn hide(dir: &Path, apps: &[App], allowed: Option<&BTreeSet<String>>) -> BTreeSet<String> {
    let hidden: BTreeSet<&str> = match allowed {
        Some(allowed) => apps
            .iter()
            .filter(|app| !allowed.contains(&app.id))
            .map(|app| app.id.as_str())
            .collect(),
        None => BTreeSet::new(),
    };
    // Ours no longer needed
    if let Ok(files) = std::fs::read_dir(dir) {
        for file in files.flatten() {
            let path = file.path();
            let Some(id) = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".desktop"))
            else {
                continue;
            };
            if !hidden.contains(id) && is_ours(&path) {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    if hidden.is_empty() {
        return BTreeSet::new();
    }
    let _ = std::fs::create_dir_all(dir);
    for app in apps.iter().filter(|app| hidden.contains(app.id.as_str())) {
        let path = dir.join(format!("{}.desktop", app.id));
        // The child's own launcher of that id is left as it is (the
        // service stops the application anyway)
        if path.exists() {
            continue;
        }
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName={}\nHidden=true\n{MARK}\n",
            app.name
        );
        if let Err(error) = std::fs::write(&path, entry) {
            eprintln!("{}: {error}", path.display());
            let _ = std::fs::remove_file(&path);
        }
    }
    hidden.into_iter().map(str::to_owned).collect()
}

/// Written by `hide`, or empty: a power cut before the disk had its words
fn is_ours(path: &Path) -> bool {
    std::fs::read_to_string(path)
        .is_ok_and(|text| text.is_empty() || text.lines().any(|line| line.trim() == MARK))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launchers_not_listed() {
        let dir = std::env::temp_dir().join(format!("sterenn-launchers-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |id: &str, extra: &str| {
            std::fs::write(
                dir.join(format!("{id}.desktop")),
                format!("[Desktop Entry]\nType=Application\nName={id}\nName[fr]={id} fr\nExec=/usr/bin/{id}\n{extra}"),
            )
            .unwrap();
        };
        write("org.example.Shown", "");
        write("org.example.Quiet", "NoDisplay=true\n");
        write("org.example.Gone", "Hidden=true\n");
        write("io.github.sterenn_os.ParentalControls", "");
        // (never hidden from a child, so not in the list a parent ticks)
        write("io.github.sterenn_os.FirstSteps", "");
        let ids = |apps: Vec<App>| apps.into_iter().map(|a| a.id).collect::<Vec<_>>();
        let dirs = [dir.clone()];
        assert_eq!(
            ids(installed_in(&dirs, "fr_FR.UTF-8")),
            ["org.example.Shown"]
        );
        let every = launchers_in(&dirs, "fr_FR.UTF-8", true);
        std::fs::remove_dir_all(&dir).unwrap();
        // Named in the language, the deleted one (Hidden) left out
        assert_eq!(
            every.iter().map(|a| a.name.as_str()).collect::<Vec<_>>(),
            [
                "io.github.sterenn_os.FirstSteps fr",
                "io.github.sterenn_os.ParentalControls fr",
                "org.example.Quiet fr",
                "org.example.Shown fr"
            ]
        );
        assert!(is_own("io.github.sterenn_os.ParentalControls"));
        // (the tour is an application the child uses, counted as one)
        assert!(!is_own("io.github.sterenn_os.FirstSteps"));
        assert!(!is_own("org.example.Shown"));
    }

    pub(super) fn app(id: &str, flatpak: Option<&str>, program: Option<&str>) -> App {
        App {
            id: id.to_owned(),
            name: id.to_uppercase(),
            comment: String::new(),
            icon: String::new(),
            flatpak: flatpak.map(str::to_owned),
            program: program.map(PathBuf::from),
            categories: Vec::new(),
        }
    }

    #[test]
    fn hidden_launchers() {
        let dir = std::env::temp_dir().join(format!("parental-apps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("mine.desktop"), "[Desktop Entry]\nName=Mine\n").unwrap();
        let apps = [
            app("a", None, None),
            app("b", None, None),
            app("mine", None, None),
        ];
        let allowed: BTreeSet<String> = ["a".to_owned()].into();
        // (the child's own launcher too: its app is not allowed either)
        assert_eq!(
            hide(&dir, &apps, Some(&allowed)),
            ["b".to_owned(), "mine".to_owned()].into()
        );
        assert!(!dir.join("a.desktop").exists());
        assert!(is_ours(&dir.join("b.desktop")));
        assert!(!is_ours(&dir.join("mine.desktop")));
        assert!(hide(&dir, &apps, None).is_empty());
        assert!(!dir.join("b.desktop").exists());
        assert!(dir.join("mine.desktop").exists());
        // Emptied by a power cut
        std::fs::write(dir.join("b.desktop"), "").unwrap();
        assert!(hide(&dir, &apps, None).is_empty());
        assert!(!dir.join("b.desktop").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn exec_program() {
        assert_eq!(
            program("sh -c 'echo'"),
            Some(std::fs::canonicalize("/bin/sh").unwrap_or("/usr/bin/sh".into()))
        );
        assert_eq!(
            program("/nonexistent/x %U"),
            Some(PathBuf::from("/nonexistent/x"))
        );
        assert_eq!(program("nonexistent-program-xyz"), None);
    }

    #[test]
    fn localized_value() {
        let mut entries = BTreeMap::new();
        entries.insert("Name".to_owned(), "Files".to_owned());
        entries.insert("Name[fr]".to_owned(), "Fichiers".to_owned());
        assert_eq!(
            entry_value(&entries, "Name", "fr_CH.UTF-8"),
            Some("Fichiers".to_owned())
        );
        assert_eq!(
            entry_value(&entries, "Name", "de_DE.UTF-8"),
            Some("Files".to_owned())
        );
    }

    #[test]
    fn a_window_s_app() {
        // By its launcher id or its last word, its Flatpak id, its program
        let game = app("org.example.Game", None, None);
        assert!(game.matches("ORG.example.game"));
        assert!(game.matches("game"));
        assert!(app("launcher", Some("com.Other.Flat"), None).matches("com.other.flat"));
        assert!(app("launcher", None, Some("/opt/x/RealGame")).matches("realgame"));
        let all = app("launcher", Some("com.other.flat"), Some("/opt/x/realgame"));
        assert!(!all.matches("other") && !all.matches("x") && !game.matches("example"));
        let mut terminal = app("org.example.Term", None, None);
        assert!(!terminal.is_terminal());
        terminal.categories = vec!["Game".to_owned()];
        assert!(!terminal.is_terminal());
        terminal.categories = vec!["System".to_owned(), "TerminalEmulator".to_owned()];
        assert!(terminal.is_terminal());
    }

    #[test]
    fn what_a_launcher_says() {
        let host = crate::host::Host::new("parental-apps-entries");
        let path = host.write(
            "/usr/share/applications/org.example.Game.desktop",
            "# Name=Not this\n[Desktop Entry]\n# Name=Nor this\nName = Game \nName=Later\n\
             Type=Application\nExec=env GAME=1 /opt/game --start\nCategories=Game;;Kids;\n\
             [Desktop Action new]\nName=New game\nIcon=other\n",
        );
        let entries = read_entry(&path).unwrap();
        assert_eq!(entries.get("Name").map(String::as_str), Some("Game"));
        assert_eq!(entries.get("Icon"), None);
        assert_eq!(read_entry(&host.path("/nowhere.desktop")), None);
        // The program after env, its words with = left out
        assert_eq!(
            program("env LANG=C /opt/game"),
            Some(PathBuf::from("/opt/game"))
        );
        assert_eq!(
            program("/usr/bin/env /opt/game %U"),
            Some(PathBuf::from("/opt/game"))
        );
        assert_eq!(program("\"/opt/my game\""), Some(PathBuf::from("/opt/my")));
        assert_eq!(program("env"), None);
        for (id, extra) in [
            ("org.example.Gnome", "OnlyShowIn=GNOME;"),
            ("org.example.Both", "OnlyShowIn=GNOME;COSMIC;"),
            ("org.example.NotHere", "NotShowIn=KDE;COSMIC;"),
            ("org.example.Elsewhere", "NotShowIn=KDE;"),
            ("org.example.Link", "Type=Link"),
        ] {
            host.write(
                &format!("/usr/local/share/applications/{id}.desktop"),
                &format!("[Desktop Entry]\nName={id}\n{extra}\nType=Application\n"),
            );
        }
        let ids = |apps: Vec<App>| apps.into_iter().map(|a| a.id).collect::<Vec<_>>();
        assert_eq!(
            ids(installed("C")),
            [
                "org.example.Game",
                "org.example.Both",
                "org.example.Elsewhere"
            ]
        );
        let every = launchers("C");
        assert_eq!(
            ids(every.clone()),
            [
                "org.example.Game",
                "org.example.Both",
                "org.example.Elsewhere",
                "org.example.Gnome",
                "org.example.NotHere"
            ]
        );
        let game = every.iter().find(|a| a.id == "org.example.Game").unwrap();
        assert_eq!(game.categories, ["Game", "Kids"]);
        assert_eq!(game.program, Some(PathBuf::from("/opt/game")));
    }

    #[test]
    fn flatpaks_of_the_system_and_of_a_child() {
        let host = crate::host::Host::new("parental-apps-flatpaks");
        assert!(system_flatpaks().is_empty());
        host.write("/var/lib/flatpak/app/org.example.Game/current", "");
        host.write("/var/lib/flatpak/app/org.mozilla.firefox/current", "");
        assert_eq!(
            system_flatpaks(),
            [
                "org.example.Game".to_owned(),
                "org.mozilla.firefox".to_owned()
            ]
            .into()
        );
        let state = |user: &str, ids: &str| {
            std::fs::create_dir_all(crate::parental_rules::state_dir()).unwrap();
            std::fs::write(own_flatpaks_path(user), ids).unwrap();
        };
        state("tom", r#"["org.own.Zebra", "org.own.Bee"]"#);
        state(
            "lea",
            r#"["org.own.Paint", "org.mozilla.firefox", "not an id!", "org.own.Paint "]"#,
        );
        std::fs::write(
            crate::parental_rules::state_dir().join("Bad Name.own-flatpaks"),
            r#"["org.own.X"]"#,
        )
        .unwrap();
        std::fs::write(crate::parental_rules::state_dir().join("lea.json"), "[]").unwrap();
        let known = [app(
            "org.mozilla.firefox",
            Some("org.mozilla.firefox"),
            None,
        )];
        let own: Vec<(String, String, String)> = own_flatpaks(&known)
            .into_iter()
            .map(|(user, app)| (user, app.id, app.name))
            .collect();
        let line =
            |user: &str, id: &str, name: &str| (user.to_owned(), id.to_owned(), name.to_owned());
        assert_eq!(
            own,
            [
                line("lea", "org.own.Paint", "Paint"),
                line("tom", "org.own.Bee", "Bee"),
                line("tom", "org.own.Zebra", "Zebra")
            ]
        );
    }

    #[test]
    fn ticked_first() {
        let app = |id: &str, categories: &[&str]| App {
            id: id.to_owned(),
            name: String::new(),
            comment: String::new(),
            icon: String::new(),
            flatpak: None,
            program: None,
            categories: categories.iter().map(|c| (*c).to_owned()).collect(),
        };
        assert!(app("org.mozilla.firefox", &["Network", "WebBrowser"]).ticked_first());
        assert!(!app("org.example.Chat", &["Network", "Chat"]).ticked_first());
        assert!(
            app(
                "io.github.sterenn_os.Downloads",
                &["Network", "FileTransfer"]
            )
            .ticked_first()
        );
    }
}
