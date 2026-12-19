//! Where a download's file goes: the Downloads folder, or a folder the
//! person chose in Settings or in Add links. Only a folder of their own,
//! in their home folder (not a hidden one) or on one of their disks
//! (/run/media/<user>), that they may write in. The window checks it
//! before asking, the engine again before writing there.

use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

/// Why a folder cannot take the files
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// Not there right now (a disk unplugged), or not a folder
    Missing,
    /// Outside the person's folders and disks, hidden, or not theirs
    Elsewhere,
}

/// The account's home folder
pub fn home() -> PathBuf {
    crate::host::env("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// The folder of the person's disks, where Files mounts them
pub fn disks() -> PathBuf {
    let user = crate::host::env("USER")
        .filter(|user| !user.is_empty() && !user.contains('/'))
        .or_else(|| Some(home().file_name()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    Path::new("/run/media").join(user)
}

/// The folder as files go into it (links followed), if it may take them
pub fn check(folder: &Path) -> Result<PathBuf, Refused> {
    check_in(folder, &home(), &disks())
}

fn check_in(folder: &Path, home: &Path, disks: &Path) -> Result<PathBuf, Refused> {
    if !folder.is_absolute() {
        return Err(Refused::Elsewhere);
    }
    let real = folder.canonicalize().map_err(|_| Refused::Missing)?;
    let found = std::fs::metadata(&real).map_err(|_| Refused::Missing)?;
    if !found.is_dir() {
        return Err(Refused::Missing);
    }
    let home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    let below = real.strip_prefix(&home).ok().or_else(|| {
        // A disk, not the folder of all of them
        let rest = real.strip_prefix(disks).ok()?;
        (rest.components().next().is_some()).then_some(rest)
    });
    let Some(below) = below else {
        return Err(Refused::Elsewhere);
    };
    let hidden = below.components().any(
        |part| matches!(part, Component::Normal(name) if name.as_encoded_bytes().starts_with(b".")),
    );
    // Theirs to write in: a disk Files mounted gives its files to the
    // person
    let owner = std::fs::metadata(&home).map(|home| home.uid()).ok();
    let theirs = owner == Some(found.uid()) && found.mode() & 0o200 != 0;
    if hidden || !theirs {
        return Err(Refused::Elsewhere);
    }
    Ok(real)
}

/// The folder as the person knows it: "Downloads", "Videos › Films" in
/// the home folder, "USB › Films" on a disk; `personal` for the home
/// folder itself
pub fn name(folder: &Path, personal: &str) -> String {
    name_in(folder, &home(), &disks(), personal)
}

fn name_in(folder: &Path, home: &Path, disks: &Path, personal: &str) -> String {
    // (a disk unplugged has no real path: the one it was given)
    let real = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
    let real_home = home.canonicalize().unwrap_or_else(|_| home.to_owned());
    let pairs: [(&Path, &Path); 4] = [
        (&real, &real_home),
        (folder, home),
        (&real, disks),
        (folder, disks),
    ];
    let below = pairs
        .into_iter()
        .find_map(|(path, base)| path.strip_prefix(base).ok());
    match below {
        Some(below) if below.as_os_str().is_empty() => personal.to_owned(),
        Some(below) => below
            .components()
            .map(|part| part.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join(" › "),
        None => folder.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_folder_of_the_person() {
        let root = std::env::temp_dir().join(format!("sterenn-place-{}", std::process::id()));
        let home = root.join("home/lea");
        let disks = root.join("media/lea");
        for folder in [
            "home/lea/Videos/Films",
            "home/lea/.cache/x",
            "media/lea/USB",
            "etc",
        ] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(home.join("notes.txt"), "").unwrap();
        let check = |folder: &Path| check_in(folder, &home, &disks);
        let films = home.join("Videos/Films");
        assert_eq!(check(&films), Ok(films.canonicalize().unwrap()));
        assert!(check(&home).is_ok());
        assert!(check(&disks.join("USB")).is_ok());
        assert_eq!(check(&disks), Err(Refused::Elsewhere));
        assert_eq!(check(&home.join(".cache/x")), Err(Refused::Elsewhere));
        assert_eq!(check(&root.join("etc")), Err(Refused::Elsewhere));
        assert_eq!(check(Path::new("Videos")), Err(Refused::Elsewhere));
        assert_eq!(check(&home.join("Gone")), Err(Refused::Missing));
        assert_eq!(check(&home.join("notes.txt")), Err(Refused::Missing));
        // Through a link: where it leads
        std::os::unix::fs::symlink(root.join("etc"), home.join("Etc")).unwrap();
        assert_eq!(check(&home.join("Etc")), Err(Refused::Elsewhere));
        // As the person knows it
        let name = |folder: &Path| name_in(folder, &home, &disks, "Personal folder");
        assert_eq!(name(&films), "Videos › Films");
        assert_eq!(name(&home.join("Downloads")), "Downloads");
        assert_eq!(name(&home), "Personal folder");
        assert_eq!(name(&disks.join("USB/Films")), "USB › Films");
        assert_eq!(name(Path::new("/srv/x")), "/srv/x");
        std::fs::remove_dir_all(&root).unwrap();
    }
}
