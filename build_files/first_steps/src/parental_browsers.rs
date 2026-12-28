// Parental controls: the rules of the browsers on the account of a child
// who has a web filter (Rules::blocks_browser_vpns), so that the filter
// keeps deciding which sites open: no VPN, no extension with one, no proxy
// nor DNS server of the browser's own. The service writes them, as root
// (parental_browser_rules.rs), as each family of browsers reads them:
// - Firefox, Zen and Floorp: a folder, the same for every child, which the
//   session's agent links in the child's own Flatpak folder.
// - Brave, Chrome and Chromium: a file for each child, in the folder of
//   their policies, which that child alone can read.
// The applications check closes one of these browsers when it runs without
// its rules (parental_watch.rs).

use crate::host;
use crate::parental_apps::{FLATPAKS, Process};
use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// Where the service keeps the rules of the browsers made from Firefox, in
/// a folder each. In /var: every version installed finds them there.
pub const RULES: &str = "/var/lib/sterenn/browser-rules";
/// The file they read in it
pub const POLICIES: &str = "policies/policies.json";
/// The start of the files of the browsers made from Chromium, before the
/// child's user id. They read a folder in the order of the names, and the
/// last file wins.
pub const CHILD_FILE: &str = "zz-sterenn-child-";

/// A browser that has rules on a child's account
#[derive(Debug, PartialEq, Eq)]
pub struct Browser {
    /// Its Flatpak's app id
    pub id: &'static str,
    pub name: &'static str,
    /// Its program's folder, in its sandbox
    program: &'static str,
    pub family: Family,
}

/// What a browser is made from: where it reads its rules
#[derive(Debug, PartialEq, Eq)]
pub enum Family {
    /// The name of its folder, in RULES and in /app/etc of its sandbox
    Firefox(&'static str),
    Chromium {
        /// The folder of its policies, on the computer
        folder: &'static str,
        /// The same as its program sees it, where a link leads to each file
        seen: &'static str,
    },
}

pub const BROWSERS: &[Browser] = &[
    Browser {
        id: "org.mozilla.firefox",
        name: "Firefox",
        program: "/app/lib/firefox",
        family: Family::Firefox("firefox"),
    },
    Browser {
        id: "app.zen_browser.zen",
        name: "Zen",
        program: "/app/zen",
        family: Family::Firefox("zen"),
    },
    Browser {
        id: "one.ablaze.floorp",
        name: "Floorp",
        program: "/app/lib/floorp",
        family: Family::Firefox("floorp"),
    },
    Browser {
        id: "com.brave.Browser",
        name: "Brave",
        program: "/app/brave",
        family: Family::Chromium {
            folder: "/etc/brave/policies/managed",
            seen: "/etc/brave/policies/managed",
        },
    },
    Browser {
        id: "com.google.Chrome",
        name: "Chrome",
        program: "/app/extra",
        family: Family::Chromium {
            folder: "/etc/opt/chrome/policies/managed",
            seen: "/etc/opt/chrome/policies/managed",
        },
    },
    Browser {
        id: "org.chromium.Chromium",
        name: "Chromium",
        program: "/app/chromium",
        family: Family::Chromium {
            folder: "/var/lib/flatpak/extension/org.chromium.Chromium.Extension.sterenn/x86_64/1/policies/managed",
            seen: "/app/chromium/extensions/policies/managed",
        },
    },
];

/// The browsers known whose VPN, their own or an extension's, no rule can
/// block: a parent who lets a child use one is told so
const WITHOUT_RULES: &[&str] = &[
    "com.google.ChromeDev",
    "com.microsoft.Edge",
    "com.microsoft.EdgeDev",
    "com.opera.Opera",
    "com.vivaldi.Vivaldi",
    "io.github.ungoogled_software.ungoogled_chromium",
    "io.gitlab.librewolf-community",
    "net.mullvad.MullvadBrowser",
    "net.waterfox.waterfox",
    "org.torproject.torbrowser-launcher",
];

/// More policy files than a computer has, and more steps than there are to
/// one: made to keep the service busy
const MOST_FILES: usize = 60;
const MOST_STEPS: usize = 100;

/// Whether an application is a browser whose VPN cannot be blocked
pub fn without_rules(id: &str) -> bool {
    WITHOUT_RULES.contains(&id)
}

/// The file of a child's rules in a folder of policies
pub fn child_file(folder: &str, uid: u32) -> PathBuf {
    host::file(folder).join(format!("{CHILD_FILE}{uid}.json"))
}

/// The folder of the rules of a browser made from Firefox
pub fn rules_folder(name: &str) -> PathBuf {
    host::file(RULES).join(name)
}

/// In the child's session: the links to the rules of the browsers made from
/// Firefox, in the account's own Flatpak folder, which Flatpak looks in
/// before the system's. Made again when they are not as they should be,
/// taken away when the account has no such rules.
pub fn link(home: &Path, wanted: bool) {
    for browser in BROWSERS {
        let Family::Firefox(name) = browser.family else {
            continue;
        };
        let rules = rules_folder(name);
        let link = home.join(format!(
            ".local/share/flatpak/extension/{}.systemconfig/x86_64/stable",
            browser.id
        ));
        let done = if !wanted {
            unlink(&link)
        } else if rules.join(POLICIES).exists() {
            make_link(&rules, &link)
        } else {
            // (the service has not written them yet: at the next turn)
            Ok(())
        };
        if let Err(error) = done {
            eprintln!("{}: {error}", link.display());
        }
    }
}

/// Takes away a link of ours, nothing else
fn unlink(link: &Path) -> std::io::Result<()> {
    match std::fs::read_link(link) {
        Ok(target) if target.starts_with(host::file(RULES)) => std::fs::remove_file(link),
        _ => Ok(()),
    }
}

fn make_link(rules: &Path, link: &Path) -> std::io::Result<()> {
    if std::fs::read_link(link).is_ok_and(|target| target == rules) {
        return Ok(());
    }
    match std::fs::symlink_metadata(link) {
        Ok(there) if there.is_dir() => std::fs::remove_dir_all(link)?,
        Ok(_) => std::fs::remove_file(link)?,
        Err(_) => {}
    }
    if let Some(folder) = link.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::os::unix::fs::symlink(rules, link)
}

/// The browser that a child's process runs without its rules. A process
/// without the computer's network opens no site: Brave, Chrome and Chromium
/// start those of their pages so, in sandboxes that have no rules.
pub fn without_its_rules(process: &Process, uid: u32) -> Option<&'static Browser> {
    let exe = process.exe.as_deref()?;
    // Its program from outside its sandbox, where it finds no rules
    if let Ok(inside) = exe.strip_prefix(FLATPAKS) {
        return BROWSERS
            .iter()
            .find(|browser| inside.starts_with(browser.id));
    }
    let mut found = BROWSERS
        .iter()
        .filter(|browser| exe.starts_with(browser.program))
        .peekable();
    found.peek()?;
    let about = |file: &str| host::file(&format!("/proc/{}/{file}", process.pid));
    let root = about("root");
    // (none: it has just ended)
    std::fs::read_link(&root).ok()?;
    // (another browser can have its program at the same place)
    let id = app_id(&root);
    let browser = found.find(|browser| id.as_deref().is_none_or(|id| id == browser.id))?;
    // A copy of the child's own in place of the system's: it can change it
    let copy = process.exe_owner.is_some_and(|owner| owner != 0)
        && host::file(FLATPAKS).join(browser.id).exists();
    let asked = match browser.family {
        // To be another application, whose rules it then looks for
        Family::Firefox(_) => has_option(process, &["app", "override"]) || as_another_app(process),
        // To find sites elsewhere than the filter says
        Family::Chromium { .. } => has_option(process, &["host-resolver-rules", "host-rules"]),
    };
    let right = !copy && !asked && browser.has_its_rules(&root, uid);
    let network = |process: PathBuf| std::fs::read_link(process).ok();
    let online = network(about("ns/net")) == network(host::file("/proc/self/ns/net"));
    (!right && online).then_some(browser)
}

/// Whether a browser was started with one of these options. The browsers
/// made from Chromium write their command line again as a single text.
fn has_option(process: &Process, options: &[&str]) -> bool {
    let mut words = process.args.iter().flat_map(|arg| arg.split_whitespace());
    words.any(|word| {
        let name = word.trim_start_matches('-');
        let name = name.split_once('=').map_or(name, |(name, _)| name);
        word.starts_with('-')
            && options
                .iter()
                .any(|option| name.eq_ignore_ascii_case(option))
    })
}

/// Whether Firefox was asked by a variable to be another application, or to
/// run as its own tests do, without any rules
fn as_another_app(process: &Process) -> bool {
    use std::io::Read;
    const VARIABLES: [&[u8]; 2] = [b"XUL_APP_FILE=", b"MOZ_DISABLE_NONLOCAL_CONNECTIONS="];
    // (more than a session ever has)
    const MOST: u64 = 1024 * 1024;
    let mut variables = Vec::new();
    let file = host::file(&format!("/proc/{}/environ", process.pid));
    if let Ok(file) = std::fs::File::open(file) {
        let _ = file.take(MOST).read_to_end(&mut variables);
    }
    // (Firefox itself leaves the first one empty for the processes of its
    // pages)
    let set = |variable: &[u8]| {
        VARIABLES
            .iter()
            .any(|name| variable.len() > name.len() && variable.starts_with(name))
    };
    variables.len() as u64 == MOST || variables.split(|byte| *byte == 0).any(set)
}

/// The app id of a sandbox, from the file Flatpak puts in it
fn app_id(root: &Path) -> Option<String> {
    let info = crate::state_files::read_theirs(&root.join(".flatpak-info"), 64 * 1024).ok()?;
    info.lines()
        .skip_while(|line| *line != "[Application]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| line.strip_prefix("name="))
        .map(str::to_owned)
}

impl Browser {
    /// Whether what the browser reads, in its sandbox, is what the service
    /// wrote: the same file, not one with the same content
    fn has_its_rules(&self, root: &Path, uid: u32) -> bool {
        match self.family {
            Family::Firefox(name) => {
                seen_in(root, Path::new(&format!("/app/etc/{name}/{POLICIES}")))
                    .is_some_and(|seen| same_file(&seen, &rules_folder(name).join(POLICIES)))
            }
            Family::Chromium { folder, seen } => {
                let ours = child_file(folder, uid);
                let Some(name) = ours.file_name() else {
                    return false;
                };
                let seen = Path::new(seen);
                // Whatever its name, another file of these can change what
                // ours says: root's alone, and not without end
                let files: Vec<_> = seen_in(root, seen)
                    .and_then(|folder| std::fs::read_dir(folder).ok())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .take(MOST_FILES + 1)
                    .collect();
                files.len() <= MOST_FILES
                    && files
                        .iter()
                        .all(|file| of_the_system(root, &seen.join(file.file_name())))
                    && seen_in(root, &seen.join(name)).is_some_and(|seen| same_file(&seen, &ours))
            }
        }
    }
}

/// Whether a file of a sandbox is root's, or leads nowhere
fn of_the_system(root: &Path, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    // (in the tests, whoever runs them)
    let system = std::fs::metadata(host::file("/")).map_or(0, |about| about.uid());
    seen_in(root, path).is_some_and(|file| match std::fs::symlink_metadata(file) {
        Ok(about) => about.uid() == system,
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    })
}

fn same_file(one: &Path, other: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    matches!(
        (std::fs::symlink_metadata(one), std::fs::symlink_metadata(other)),
        (Ok(one), Ok(other)) if one.is_file() && one.dev() == other.dev() && one.ino() == other.ino()
    )
}

/// Where a path leads for a process whose root folder is `root`: each link
/// is followed from that folder, as the process does. None when it is too
/// long, goes round in circles, or through /proc, whose links lead anywhere.
fn seen_in(root: &Path, path: &Path) -> Option<PathBuf> {
    let parts = |path: &Path| -> Vec<OsString> {
        path.components()
            .rev()
            .filter_map(|part| match part {
                Component::Normal(_) | Component::ParentDir => Some(part.as_os_str().to_owned()),
                _ => None,
            })
            .collect()
    };
    let mut left = parts(path);
    let mut at = PathBuf::new();
    let mut steps = 0;
    while let Some(part) = left.pop() {
        steps += 1;
        if steps > MOST_STEPS {
            return None;
        }
        if part == ".." {
            at.pop();
            continue;
        }
        let next = at.join(&part);
        if next == Path::new("proc") {
            return None;
        }
        match std::fs::read_link(root.join(&next)) {
            Ok(target) => {
                if target.is_absolute() {
                    at = PathBuf::new();
                }
                left.extend(parts(&target));
            }
            // (not a link, or not there)
            Err(_) => at = next,
        }
    }
    Some(root.join(at))
}

#[cfg(test)]
#[path = "parental_browsers_tests.rs"]
mod tests;
