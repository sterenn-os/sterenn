// Parental controls, in a child's session: the dock follows the applications
// hidden from the child (parental_apps::hide). A pinned application whose
// launcher is hidden would show a blank icon that opens nothing: it leaves
// the dock while it is not allowed, and comes back to its place once it is.

use std::collections::BTreeSet;
use std::path::Path;

use sterenn_apps::{host, system};

/// The dock's apps (cosmic-app-list's favorites: launcher ids)
const FAVORITES: &str = "cosmic/com.system76.CosmicAppList/v1/favorites";
/// The apps taken out of the dock, one "place id" a line (in the state
/// folder). The place is in the whole dock, the apps taken out included
const TAKEN_OUT: &str = "sterenn/dock-hidden";

/// Takes the hidden applications out of the account's dock, and puts back
/// those allowed again. A dock this version cannot read is left as it is.
pub(super) fn follow(hidden: &BTreeSet<String>) {
    let state = system::xdg("XDG_STATE_HOME", ".local/state").join(TAKEN_OUT);
    let mut taken = read_taken(&state);
    taken.sort();
    if hidden.is_empty() && taken.is_empty() {
        return;
    }
    let file = system::xdg("XDG_CONFIG_HOME", ".config").join(FAVORITES);
    // The account's dock, else the system's
    let Some(favorites) = std::fs::read_to_string(&file)
        .or_else(|_| std::fs::read_to_string(host::file("/usr/share").join(FAVORITES)))
        .ok()
        .and_then(|text| ron::from_str::<Vec<String>>(&text).ok())
    else {
        return;
    };
    let (dock, out) = arrange(&favorites, &taken, hidden);
    if dock != favorites {
        let written = ron::ser::to_string_pretty(&dock, ron::ser::PrettyConfig::new())
            .map_err(std::io::Error::other)
            .and_then(|text| {
                file.parent().map_or(Ok(()), std::fs::create_dir_all)?;
                system::write_whole(&file, text)
            });
        if let Err(error) = written {
            eprintln!(
                "Could not write the dock's apps in {}: {error}",
                file.display()
            );
            return;
        }
    }
    if out != taken {
        let lines: String = out
            .iter()
            .map(|(place, id)| format!("{place} {id}\n"))
            .collect();
        let written = if lines.is_empty() {
            std::fs::remove_file(&state).or_else(|error| match error.kind() {
                std::io::ErrorKind::NotFound => Ok(()),
                _ => Err(error),
            })
        } else {
            state
                .parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| system::write_whole(&state, lines))
        };
        if let Err(error) = written {
            eprintln!("{}: {error}", state.display());
        }
    }
    // The dock's app list follows its favorites at once, but keeps the
    // launchers it read when it started: an app back in the dock would keep
    // the blank icon of its hidden launcher. COSMIC's panel starts the app
    // list again at once when it ends (as webapp_launcher::restart_dock).
    if dock.iter().any(|id| !favorites.contains(id)) {
        restart_app_list();
    }
}

/// The dock with the hidden apps out and those allowed again back at their
/// place, and the apps out of it with their places in the whole dock
fn arrange(
    favorites: &[String],
    taken: &[(usize, String)],
    hidden: &BTreeSet<String>,
) -> (Vec<String>, Vec<(usize, String)>) {
    // The whole dock: the apps taken out back at their places (in the order
    // of their places, so that each finds its own), unless pinned again
    let mut whole = favorites.to_vec();
    let mut taken = taken.to_vec();
    taken.sort();
    for (place, id) in taken {
        if !whole.contains(&id) {
            whole.insert(place.min(whole.len()), id);
        }
    }
    let mut dock = Vec::with_capacity(whole.len());
    let mut out = Vec::new();
    for (place, id) in whole.into_iter().enumerate() {
        if hidden.contains(&id) {
            out.push((place, id));
        } else {
            dock.push(id);
        }
    }
    (dock, out)
}

fn read_taken(path: &Path) -> Vec<(usize, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let (place, id) = line.split_once(' ')?;
            Some((place.parse().ok()?, id.trim().to_owned()))
        })
        .filter(|(_, id)| !id.is_empty())
        .collect()
}

/// Ends this account's dock app list (cosmic-app-list)
fn restart_app_list() {
    use std::os::unix::fs::MetadataExt;
    let Ok(uid) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return;
    };
    let _ = host::program("pkill")
        .args(["--uid", &uid.to_string(), "--exact", "cosmic-app-list"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    fn set(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|id| (*id).to_owned()).collect()
    }

    #[test]
    fn hidden_apps_leave_the_dock_and_come_back_to_their_place() {
        let image = ids(&["tools", "firefox", "files", "term", "edit", "store"]);
        // A new child: Control Center, the terminal and the store not allowed
        let (dock, out) = arrange(&image, &[], &set(&["tools", "term", "store"]));
        assert_eq!(dock, ids(&["firefox", "files", "edit"]));
        assert_eq!(
            out,
            [(0, "tools".into()), (3, "term".into()), (5, "store".into())]
        );
        // Nothing changes on the next look
        assert_eq!(
            arrange(&dock, &out, &set(&["tools", "term", "store"])),
            (dock.clone(), out.clone())
        );
        // The terminal allowed: back between Files and the editor
        let (dock, out) = arrange(&dock, &out, &set(&["tools", "store"]));
        assert_eq!(dock, ids(&["firefox", "files", "term", "edit"]));
        assert_eq!(out, [(0, "tools".into()), (5, "store".into())]);
        // Time up, Firefox hidden too: its place is kept with the others'
        let (dock, out) = arrange(&dock, &out, &set(&["tools", "store", "firefox"]));
        assert_eq!(dock, ids(&["files", "term", "edit"]));
        // No more rules: the dock of the image again
        let (dock, out) = arrange(&dock, &out, &BTreeSet::new());
        assert_eq!(dock, image);
        assert!(out.is_empty());
    }

    #[test]
    fn the_child_s_own_changes_are_kept() {
        // Pinned again meanwhile (allowed while the session was closed):
        // where the child put it
        let (dock, out) = arrange(
            &ids(&["firefox", "term", "edit"]),
            &[(3, "term".into())],
            &BTreeSet::new(),
        );
        assert_eq!(dock, ids(&["firefox", "term", "edit"]));
        assert!(out.is_empty());
        // A shorter dock: at its end
        let (dock, _) = arrange(&ids(&["firefox"]), &[(4, "store".into())], &BTreeSet::new());
        assert_eq!(dock, ids(&["firefox", "store"]));
    }

    #[test]
    fn the_account_s_dock_follows_its_rules() {
        let host = host::Host::new("parental-dock");
        host.program("pkill", "");
        host.write(
            &format!("/usr/share/{FAVORITES}"),
            r#"["tools", "firefox", "files", "term"]"#,
        );
        let mine = format!("/home/lea/.config/{FAVORITES}");
        let state = format!("/home/lea/.local/state/{TAKEN_OUT}");
        let dock = || {
            let text = std::fs::read_to_string(host.path(&mine)).unwrap();
            ron::from_str::<Vec<String>>(&text).unwrap()
        };
        // Everything allowed: the account keeps the dock of the image
        follow(&BTreeSet::new());
        assert!(!host.exists(&mine));
        follow(&set(&["tools", "term"]));
        assert_eq!(dock(), ids(&["firefox", "files"]));
        assert_eq!(
            std::fs::read_to_string(host.path(&state)).unwrap(),
            "0 tools\n3 term\n"
        );
        assert!(host.calls().is_empty());
        // The terminal allowed: the app list starts again, for its icon
        follow(&set(&["tools"]));
        assert_eq!(dock(), ids(&["firefox", "files", "term"]));
        assert_eq!(host.calls().len(), 1);
        assert!(host.calls()[0].ends_with("--exact cosmic-app-list"));
        // No more rules: nothing left to remember
        follow(&BTreeSet::new());
        assert_eq!(dock(), ids(&["tools", "firefox", "files", "term"]));
        assert!(!host.exists(&state));
        // A dock this version cannot read is left as it is
        host.write(&mine, "(1)");
        follow(&set(&["tools"]));
        assert_eq!(std::fs::read_to_string(host.path(&mine)).unwrap(), "(1)");
        assert!(!host.exists(&state));
    }

    #[test]
    fn taken_out_file() {
        let path = std::env::temp_dir().join(format!("sterenn-dock-hidden-{}", std::process::id()));
        std::fs::write(
            &path,
            "0 io.github.sterenn_os.Tools\nbad line\n5 com.system76.CosmicStore\n",
        )
        .unwrap();
        let taken = read_taken(&path);
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            taken,
            [
                (0, "io.github.sterenn_os.Tools".into()),
                (5, "com.system76.CosmicStore".into())
            ]
        );
    }
}
