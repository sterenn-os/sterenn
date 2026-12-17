// Parental controls' service: what it reads of a child's session. The
// application in front, which the session's agent writes, and whether that
// agent runs (it then tells the child what was refused, with a button to
// ask a parent: parental_asks.rs).

use super::*;

/// The agent of a child's session (parental_agent.rs): the system's
/// program, with --agent
const AGENT: &str = "/usr/libexec/sterenn-parental-controls";

/// Whether a child's session has its agent. A program of the child could
/// pass for it: the child would then only miss its own messages.
pub(super) fn agent_running(uid: u32) -> bool {
    agent_among(&parental_apps::processes(uid))
}

fn agent_among(processes: &[parental_apps::Process]) -> bool {
    processes.iter().any(|process| {
        process.exe.as_deref() == Some(Path::new(AGENT))
            && process.host_program
            && process.args.iter().skip(1).any(|arg| arg == "--agent")
    })
}

/// The home folder of an account
fn home(user: &str) -> Option<std::path::PathBuf> {
    let output = Command::new("getent")
        .args(["passwd", user])
        .output()
        .ok()?;
    let line = String::from_utf8_lossy(&output.stdout).into_owned();
    let home = line.trim_end().split(':').nth(5)?;
    home.starts_with('/').then(|| home.into())
}

/// The application in front in a child's session: the app id its agent
/// wrote less than half a minute ago (parental_rules::FOCUS). The file is
/// the child's: opened without following links, without waiting (not a
/// pipe), a few bytes at most, and only an app id is kept from it.
pub(super) fn focused_app(user: &str) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    let path = home(user)?.join(parental_rules::FOCUS);
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc_flags())
        .open(path)
        .ok()?;
    let metadata = file.metadata().ok()?;
    if !metadata.is_file()
        || metadata
            .modified()
            .ok()?
            .elapsed()
            .unwrap_or_default()
            .as_secs()
            > parental_rules::FOCUS_FRESH
    {
        return None;
    }
    let mut text = String::new();
    file.take(256).read_to_string(&mut text).ok()?;
    parental_rules::clean_app_id(&text)
}

/// The explorer's missions a child completed, kept where the parents read
/// them (missions_progress.rs), when they changed. The child's file is read
/// as the application in front is, and only the missions known are kept.
pub(super) fn missions_seen(user: &str) {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    use sterenn_core::missions_progress::{self, Progress};
    let mut text = String::new();
    let read = home(user).and_then(|home| {
        let file = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc_flags())
            .open(home.join(missions_progress::STATE))
            .ok()?;
        file.metadata().ok()?.is_file().then_some(())?;
        file.take(missions_progress::MOST)
            .read_to_string(&mut text)
            .ok()
    });
    let seen = match read {
        Some(_) => missions_progress::progress(&text),
        None => Progress::default(),
    };
    let path = missions_progress::summary_path(user);
    let kept = std::fs::read_to_string(&path).ok();
    if kept.as_deref().map(missions_progress::progress) == Some(seen.clone())
        || (kept.is_none() && seen.done.is_empty())
    {
        return;
    }
    if let Err(error) = write_private(&path, &seen.to_json()) {
        eprintln!("{user}: could not keep the missions done: {error}");
    }
}

/// The apps of a child's own Flatpak installation, kept where the parents
/// read them (parental_apps::own_flatpaks), when they changed. Only the
/// folder names that are app ids, in folders that are not links.
pub(super) fn own_flatpaks_seen(user: &str) {
    let ids = home(user)
        .map(|home| own_flatpaks_in(&home))
        .unwrap_or_default();
    let path = parental_apps::own_flatpaks_path(user);
    let kept: Option<Vec<String>> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok());
    if kept.as_ref() == Some(&ids) || (kept.is_none() && ids.is_empty()) {
        return;
    }
    let text = serde_json::Value::from(ids).to_string();
    if let Err(error) = write_private(&path, &text) {
        eprintln!("{user}: could not list the apps of its own: {error}");
    }
}

fn own_flatpaks_in(home: &Path) -> Vec<String> {
    let mut dir = home.to_path_buf();
    for part in [".local", "share", "flatpak", "app"] {
        dir.push(part);
        if !std::fs::symlink_metadata(&dir).is_ok_and(|meta| meta.is_dir()) {
            return Vec::new();
        }
    }
    let mut ids: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            (parental_rules::clean_app_id(&name).as_deref() == Some(name.as_str())).then_some(name)
        })
        .take(200)
        .collect();
    ids.sort();
    ids
}

/// O_NOFOLLOW | O_NONBLOCK (Linux's values; no libc crate here)
fn libc_flags() -> i32 {
    const O_NOFOLLOW: i32 = if cfg!(any(target_arch = "aarch64", target_arch = "arm")) {
        0o100_000
    } else {
        0o400_000
    };
    O_NOFOLLOW | 0o4000
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_apps_of_a_child_s_own_installation() {
        let home = std::env::temp_dir().join(format!("sterenn-own-{}", std::process::id()));
        let apps = home.join(".local/share/flatpak/app");
        for id in ["org.example.Game", "com.example.Draw", "not an id"] {
            std::fs::create_dir_all(apps.join(id)).unwrap();
        }
        assert_eq!(
            own_flatpaks_in(&home),
            ["com.example.Draw", "org.example.Game"]
        );
        // A link on the way: nothing
        std::fs::rename(home.join(".local/share"), home.join("share")).unwrap();
        std::os::unix::fs::symlink(home.join("share"), home.join(".local/share")).unwrap();
        assert!(own_flatpaks_in(&home).is_empty());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_agent_is_the_system_s_program() {
        let process = |exe: &str, args: &[&str], host: bool| parental_apps::Process {
            pid: 1,
            exe: Some(exe.into()),
            exe_owner: Some(0),
            cgroup: String::new(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            host_root: true,
            host_program: host,
        };
        assert!(agent_among(&[process(AGENT, &[AGENT, "--agent"], true)]));
        // The window, a copy of it, or the same path in a sandbox
        assert!(!agent_among(&[process(
            AGENT,
            &[AGENT, "--more-time"],
            true
        )]));
        assert!(!agent_among(&[process(
            "/home/lea/agent",
            &["x", "--agent"],
            true
        )]));
        assert!(!agent_among(&[process(AGENT, &[AGENT, "--agent"], false)]));
        assert!(!agent_among(&[]));
    }
}
