// Parental controls' service: what it reads of a child's session. The
// application in front, which the session's agent writes, and whether that
// agent runs (it then tells the child what was refused, with a button to
// ask a parent: parental_asks.rs).

use super::*;
use sterenn_core::kernel::{O_NOFOLLOW, O_NONBLOCK};
use sterenn_core::state_files::read_theirs;

/// The agent of a child's session (parental_agent.rs): the system's
/// program of the apps, run as Parental controls with --agent
const AGENT: &str = "/usr/libexec/sterenn-apps";
const AGENT_NAME: &str = "sterenn-parental-controls";

/// Whether a child's session has its agent. A program of the child could
/// pass for it: the child would then only miss its own messages.
pub(super) fn agent_running(uid: u32) -> bool {
    agent_among(&parental_apps::processes(uid))
}

fn agent_among(processes: &[parental_apps::Process]) -> bool {
    processes.iter().any(|process| {
        let name = process.args.first().map_or("", String::as_str);
        process.exe.as_deref() == Some(Path::new(AGENT))
            && process.host_program
            && name.ends_with(AGENT_NAME)
            && process.args.iter().skip(1).any(|arg| arg == "--agent")
    })
}

/// The home folder of an account
fn home(user: &str) -> Option<std::path::PathBuf> {
    let home = passwd(user, 5)?;
    home.starts_with('/').then(|| host::file(&home))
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
        .custom_flags(O_NOFOLLOW | O_NONBLOCK)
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
    use sterenn_core::missions_progress::{self, Progress};
    let seen = home(user)
        .and_then(|home| {
            read_theirs(
                &home.join(missions_progress::STATE),
                missions_progress::MOST,
            )
            .ok()
        })
        .map_or_else(Progress::default, |text| missions_progress::progress(&text));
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

#[cfg(test)]
#[path = "parental_session_tests.rs"]
mod tests;
