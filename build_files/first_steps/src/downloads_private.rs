// A private window's downloads, once the person turned on "Private windows
// too": the list shows them while they run, as the browser does, and keeps
// the browser's promise after that. Never written in the journal
// (downloads_state.rs), no notification, and their line leaves as soon as
// they end. A file the engine receives for one goes under a hidden name
// that tells nothing of it, deleted at the engine's next start if it was
// left unfinished.

use crate::downloads_state::{Engine, Event};
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use sterenn_core::downloads_list::{PRIVATE_PART, State};

impl Engine {
    /// Private lines that ended leave; so do the browser's own while it is
    /// gone, or once the switch is off (a file the engine receives goes on
    /// to its end). True when a line left.
    pub fn tidy_private(&mut self) -> bool {
        let on = self.settings.private;
        let before = self.items.len();
        let browsers = &self.browsers;
        self.items.retain(|item| {
            let gone = !browsers
                .get(&item.browser)
                .is_some_and(|link| link.sessions > 0);
            !(item.private && (item.state == State::Done || (item.mirror && (!on || gone))))
        });
        let left = self.items.len() != before;
        if left {
            self.changed();
        }
        left
    }
}

/// An event about a private line: nothing is shown of it
pub fn hidden(event: &Event) -> bool {
    match event {
        Event::Started(item) | Event::Arrived(item) | Event::NeedsYou(item) => item.private,
    }
}

/// The part files of private lines left unfinished (the engine stopped, or
/// the computer): deleted, they are no longer on the list
pub fn clean_parts(folder: &Path) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    let uid = crate::uid();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with(PRIVATE_PART) || !name.ends_with(".part") {
            continue;
        }
        let path = entry.path();
        if std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file() && meta.uid() == uid) {
            let _ = std::fs::remove_file(&path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_core::downloads_list::Item;

    fn engine(name: &str) -> (Engine, std::path::PathBuf) {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        (Engine::load(&folder, &folder.join("state")), folder)
    }

    fn private_line(engine: &mut Engine, mirror: bool, state: State) -> u64 {
        let id = engine.next_id();
        let mut item = Item::new(id, "https://example.org/a.iso", &engine.folder.clone(), 1);
        item.name = "a.iso".into();
        item.browser = "org.mozilla.firefox".into();
        item.private = true;
        item.mirror = mirror;
        item.state = state;
        engine.items.push(item);
        id
    }

    #[test]
    fn a_private_line_leaves_no_trace() {
        let (mut engine, folder) = engine("private");
        engine.settings.private = true;
        engine
            .browsers
            .entry("org.mozilla.firefox".into())
            .or_default()
            .sessions = 1;
        let running = private_line(&mut engine, true, State::Running);
        let fetched = private_line(&mut engine, false, State::Running);
        let failed = private_line(&mut engine, false, State::Failed);
        let normal = engine.add("https://example.org/b.iso").unwrap();
        assert!(!engine.tidy_private());
        // Never in the journal, and no mark to resume at the next sign-in
        engine.changed();
        engine.save().unwrap();
        let journal = std::fs::read_to_string(
            folder
                .join("state")
                .join(sterenn_core::downloads_list::LIST),
        )
        .unwrap();
        assert!(!journal.contains("a.iso"));
        assert!(journal.contains("b.iso"));
        // Arrived: no notification, and the line leaves
        let item = engine.item_mut(fetched).unwrap();
        item.state = State::Done;
        assert!(hidden(&Event::Arrived(item.clone())));
        assert!(engine.tidy_private());
        assert!(engine.item(fetched).is_none());
        // The switch goes off: the browser's own line leaves at once; a
        // failed one the engine received waits for the person, in memory
        engine.settings.private = false;
        engine.tidy_private();
        assert!(engine.item(running).is_none());
        assert!(engine.item(failed).is_some() && engine.item(normal).is_some());
        // The browser went: its private lines go with it
        engine.settings.private = true;
        let running = private_line(&mut engine, true, State::Running);
        engine
            .browsers
            .get_mut("org.mozilla.firefox")
            .unwrap()
            .sessions = 0;
        engine.tidy_private();
        assert!(engine.item(running).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn leftover_parts_go() {
        let (engine, folder) = engine("private-parts");
        let id = 42;
        let mut item = Item::new(id, "https://example.org/a.iso", &folder, 1);
        item.name = "secret.iso".into();
        item.private = true;
        let part = item.part_path();
        assert!(!part.to_string_lossy().contains("secret"));
        std::fs::write(&part, b"x").unwrap();
        std::fs::write(folder.join("kept.iso.part"), b"x").unwrap();
        clean_parts(&engine.folder);
        assert!(!part.exists());
        assert!(folder.join("kept.iso.part").exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
