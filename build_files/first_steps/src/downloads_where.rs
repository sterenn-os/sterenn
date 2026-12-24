// Where the engine puts each new line's file (downloads_place.rs): the
// folder the person chose, while it is there, else the Downloads folder.
// The folder Add links picked, for the lines it adds. A browser's own
// folder for the files it hands over. A line keeps its folder.

use crate::downloads_fetch::Failure;
use crate::downloads_state::Engine;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use sterenn_core::downloads_place::{self as place, Refused};

impl Engine {
    /// The folder new lines go to
    pub fn target(&self) -> PathBuf {
        if let Some(picked) = &self.picked {
            return picked.clone();
        }
        self.chosen
            .as_deref()
            .and_then(|chosen| place::check(chosen).ok())
            .unwrap_or_else(|| self.folder.clone())
    }

    /// "Change…" in Settings. An empty path goes back to the Downloads
    /// folder. False when the folder may not take the files.
    pub fn choose(&mut self, folder: &str) -> bool {
        let chosen = if folder.is_empty() {
            None
        } else {
            match place::check(Path::new(folder)) {
                Ok(real) => Some(real),
                Err(_) => return false,
            }
        };
        let downloads = self.folder.canonicalize().ok();
        self.chosen = chosen.filter(|chosen| Some(chosen) != downloads.as_ref());
        self.changed();
        true
    }

    /// The new lines `add` makes go to the folder Add links picked, if
    /// that folder may take them. Lines already on the list keep theirs
    pub fn adding_to<T>(&mut self, folder: Option<&str>, add: impl FnOnce(&mut Engine) -> T) -> T {
        self.picked = folder.and_then(|folder| place::check(Path::new(folder)).ok());
        let added = add(self);
        self.picked = None;
        added
    }

    /// The folder of a line whose file starts: one that is gone (a disk
    /// unplugged) is given up while nothing arrived there yet, else the
    /// line waits for it
    pub fn folder_of(&mut self, id: u64) -> Result<PathBuf, Failure> {
        let (target, downloads) = (self.target(), self.folder.clone());
        let item = self.item_mut(id).ok_or(Failure::Stopped)?;
        if item.folder == downloads || place::check(&item.folder).is_ok() {
            return Ok(item.folder.clone());
        }
        if item.got == 0 {
            item.folder.clone_from(&target);
            return Ok(target);
        }
        Err(Failure::Offline)
    }

    /// For the window: the folder chosen, and whether it is missing now
    pub fn place(&self) -> Value {
        let chosen = self.chosen.as_ref();
        let missing = chosen.is_some_and(|chosen| place::check(chosen) == Err(Refused::Missing));
        json!({
            "downloads": self.folder.to_string_lossy(),
            "chosen": chosen.map(|chosen| chosen.to_string_lossy()),
            "missing": missing,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_core::host;

    #[test]
    fn new_files_go_where_the_person_chose() {
        let host = host::Host::new("engine-where");
        let home = std::env::temp_dir().join(format!("sterenn-where-{}", std::process::id()));
        let films = home.join("Videos/Films");
        std::fs::create_dir_all(&films).unwrap();
        std::fs::create_dir_all(home.join(".cache")).unwrap();
        host.set_env("HOME", home.to_str().unwrap());
        let downloads = home.join("Downloads");
        let mut engine = Engine::load(&downloads, &home.join("state"));
        assert_eq!(engine.target(), downloads);
        // Only a folder of the person's own
        assert!(!engine.choose(home.join(".cache").to_str().unwrap()));
        assert!(!engine.choose("/etc"));
        assert!(engine.choose(films.to_str().unwrap()));
        let films = films.canonicalize().unwrap();
        assert_eq!(engine.target(), films);
        let first = engine.add("https://example.org/a.iso").unwrap();
        assert_eq!(engine.item(first).unwrap().folder, films);
        // The folder Add links picked, for its own lines only
        let links = ["https://example.org/a.iso", "https://example.org/b.iso"];
        let picked = Some(home.to_str().unwrap());
        let added: Vec<u64> = engine.adding_to(picked, |engine| {
            links.iter().filter_map(|link| engine.add(link)).collect()
        });
        let second = added[1];
        assert_eq!(added[0], first);
        let real_home = home.canonicalize().unwrap();
        assert_eq!(engine.item(second).unwrap().folder, real_home);
        assert_eq!(engine.item(first).unwrap().folder, films);
        assert_eq!(engine.target(), films);
        // Unplugged: new lines go to the Downloads folder, a line that
        // started there waits for it, one that did not goes on elsewhere
        std::fs::remove_dir(&films).unwrap();
        assert_eq!(engine.target(), downloads);
        assert_eq!(engine.place()["missing"], true);
        engine.item_mut(second).unwrap().folder.clone_from(&films);
        engine.item_mut(second).unwrap().got = 10;
        assert!(matches!(engine.folder_of(second), Err(Failure::Offline)));
        assert_eq!(engine.folder_of(first).unwrap(), downloads);
        // Back to the Downloads folder
        assert!(engine.choose(""));
        assert_eq!(engine.chosen, None);
        assert_eq!(engine.place()["missing"], false);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
