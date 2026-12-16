// A torrent's files, as the engine trusts them: their paths (which the
// torrent service tells, and which a hostile torrent writes) checked part
// by part, and, once arrived, each file asked for moved from the service's
// holding folder into the Downloads folder: plain files only, never
// through a link, without the right to run, under a name free there.

use crate::downloads_files as files;
use std::io;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Parts of a path, at most, and its length in bytes
const MOST_DEPTH: usize = 32;
const MOST_PATH: usize = 4096;

/// A path inside a torrent, part by part; None when it could leave its
/// folder or is not a name: empty, ".", "..", absolute, a control
/// character, a part longer than a file system allows
pub fn checked(path: &str) -> Option<Vec<&str>> {
    if path.is_empty() || path.len() > MOST_PATH || path.starts_with('/') {
        return None;
    }
    let parts: Vec<&str> = path.split('/').collect();
    let fine = parts.len() <= MOST_DEPTH
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && part.len() <= 255
                && !part.chars().any(char::is_control)
        });
    fine.then_some(parts)
}

/// All the paths of a torrent: checked, and under one folder when there
/// are several (as Transmission writes them: "Name/sub/file")
pub fn all_checked<'a>(paths: impl IntoIterator<Item = &'a str>) -> bool {
    let mut top: Option<&str> = None;
    let mut count = 0;
    let mut nested = false;
    for path in paths {
        let Some(parts) = checked(path) else {
            return false;
        };
        nested |= parts.len() > 1;
        match top {
            None => top = Some(parts[0]),
            Some(top) if top != parts[0] => return false,
            Some(_) => {}
        }
        count += 1;
    }
    count > 0 && (count == 1 || nested)
}

/// The mode of a file that arrived: readable as the account's other
/// files, never runnable
fn file_mode() -> u32 {
    0o666 & !umask()
}

/// The process's umask, as /proc tells it (022 when it does not)
fn umask() -> u32 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("Umask:"))
                .and_then(|value| u32::from_str_radix(value.trim(), 8).ok())
        })
        .unwrap_or(0o022)
        & 0o777
}

/// The holding folder's path to a file, each part a plain folder (the
/// last one a plain file), none of them a link
fn plain_file(holding: &Path, parts: &[&str]) -> Option<PathBuf> {
    let mut path = holding.to_owned();
    for (at, part) in parts.iter().enumerate() {
        path.push(part);
        let meta = path.symlink_metadata().ok()?;
        let last = at + 1 == parts.len();
        if (last && !meta.is_file()) || (!last && !meta.is_dir()) {
            return None;
        }
    }
    Some(path)
}

/// One file to its new place, which must not exist yet: a hard link (the
/// same disk), else a copy (copy-on-write on Btrfs); the original goes
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            // A link made on what was replaced in between is undone
            if !to.symlink_metadata()?.is_file() {
                std::fs::remove_file(to)?;
                return Err(io::Error::other("not a plain file"));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Err(error),
        Err(_) => {
            let mut source = std::fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(from)?;
            if !source.metadata()?.is_file() {
                return Err(io::Error::other("not a plain file"));
            }
            let mut target = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(to)?;
            if let Err(error) = io::copy(&mut source, &mut target) {
                drop(target);
                let _ = std::fs::remove_file(to);
                return Err(error);
            }
        }
    }
    std::fs::set_permissions(to, std::fs::Permissions::from_mode(file_mode()))?;
    std::fs::remove_file(from)
}

/// The files asked for, from the holding folder into `downloads`: the
/// torrent's one file, or its folder with the files asked for. Returns
/// the name it got there.
pub fn arrive(
    holding: &Path,
    downloads: &Path,
    paths: &[String],
    taken: impl Fn(&str) -> bool,
) -> io::Result<String> {
    let checked_paths: Vec<Vec<&str>> = paths
        .iter()
        .map(|path| checked(path).ok_or_else(|| io::Error::other("a path is not a name")))
        .collect::<io::Result<_>>()?;
    let Some(first) = checked_paths.first() else {
        return Err(io::Error::other("no file"));
    };
    let wanted = files::clean_name(first[0]);
    if checked_paths.len() == 1 && first.len() == 1 {
        let from =
            plain_file(holding, first).ok_or_else(|| io::Error::other("not a plain file"))?;
        let name = place(&wanted, downloads, &taken, |to| move_file(&from, to))?;
        relabel(&downloads.join(&name));
        return Ok(name);
    }
    let name = place(&wanted, downloads, &taken, |to| std::fs::create_dir(to))?;
    let top = downloads.join(&name);
    for parts in &checked_paths {
        let from =
            plain_file(holding, parts).ok_or_else(|| io::Error::other("not a plain file"))?;
        let mut folder = top.clone();
        for part in &parts[1..parts.len() - 1] {
            folder.push(files::clean_name(part));
            match folder.symlink_metadata() {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(io::Error::other("a file is where a folder goes")),
                Err(_) => std::fs::create_dir(&folder)?,
            }
        }
        let wanted = files::clean_name(parts[parts.len() - 1]);
        place(&wanted, &folder, &|_: &str| false, |to| {
            move_file(&from, to)
        })?;
    }
    relabel(&top);
    Ok(name)
}

/// `make` on the first free name of `folder`, from `wanted` on ("film
/// (1).mkv"...): never over something there
fn place(
    wanted: &str,
    folder: &Path,
    taken: &dyn Fn(&str) -> bool,
    make: impl Fn(&Path) -> io::Result<()>,
) -> io::Result<String> {
    for _ in 0..100 {
        let name = files::free_name(folder, wanted, taken);
        let path = folder.join(&name);
        match make(&path) {
            Ok(()) => return Ok(name),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("no free name"))
}

/// Files made by the torrent service carry its folder's SELinux label:
/// they get the one of where they are now
fn relabel(path: &Path) {
    let restorecon = Path::new("/usr/sbin/restorecon");
    if restorecon.exists() && Path::new("/sys/fs/selinux/enforce").exists() {
        let _ = std::process::Command::new(restorecon)
            .arg("-R")
            .arg("--")
            .arg(path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// The torrent service's folder for one torrent, and everything in it
pub fn remove_holding(holding: &Path) {
    if holding
        .symlink_metadata()
        .is_ok_and(|meta| meta.is_dir() && meta.uid() == crate::uid())
    {
        let _ = std::fs::remove_dir_all(holding);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "sterenn-torrent-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn hostile_paths() {
        assert_eq!(
            checked("Film/sub/a.mkv"),
            Some(vec!["Film", "sub", "a.mkv"])
        );
        for bad in [
            "",
            "/etc/passwd",
            "../a",
            "Film/../../a",
            "Film/./a",
            "Film//a",
            "Film/a\n.mkv",
            "Film/a\u{7f}",
        ] {
            assert_eq!(checked(bad), None, "{bad:?}");
        }
        assert_eq!(checked("a/".repeat(40).trim_end_matches('/')), None);
        assert_eq!(checked(&"x".repeat(256)), None);
        assert!(all_checked(["Film/a.mkv", "Film/b/c.srt"]));
        assert!(all_checked(["linux.iso"]));
        // Two roots, two loose files, a hostile path among good ones
        assert!(!all_checked(["Film/a.mkv", "Other/b.mkv"]));
        assert!(!all_checked(["a.mkv", "b.mkv"]));
        assert!(!all_checked(["Film/a.mkv", "Film/../b"]));
        assert!(!all_checked(Vec::<&str>::new()));
    }

    #[test]
    fn files_arrive_without_the_right_to_run() {
        let holding = scratch("holding");
        let downloads = scratch("downloads");
        std::fs::create_dir_all(holding.join("Film/sub")).unwrap();
        for (path, mode) in [
            ("Film/a.mkv", 0o700),
            ("Film/sub/b.srt", 0o600),
            ("Film/c.nfo", 0o600),
        ] {
            std::fs::write(holding.join(path), path).unwrap();
            std::fs::set_permissions(holding.join(path), std::fs::Permissions::from_mode(mode))
                .unwrap();
        }
        // Something of that name is there already: the folder gets another
        std::fs::create_dir(downloads.join("Film")).unwrap();
        let paths = vec!["Film/a.mkv".to_owned(), "Film/sub/b.srt".to_owned()];
        let name = arrive(&holding, &downloads, &paths, |_| false).unwrap();
        assert_eq!(name, "Film (1)");
        let arrived = downloads.join("Film (1)/a.mkv");
        assert_eq!(std::fs::read_to_string(&arrived).unwrap(), "Film/a.mkv");
        assert_eq!(arrived.metadata().unwrap().mode() & 0o111, 0);
        assert!(downloads.join("Film (1)/sub/b.srt").is_file());
        // What was not asked for stays behind, and goes with the holding folder
        assert!(!downloads.join("Film (1)/c.nfo").exists());
        assert!(!holding.join("Film/a.mkv").exists());
        remove_holding(&holding);
        assert!(!holding.exists());
        let _ = std::fs::remove_dir_all(&downloads);
    }

    #[test]
    fn links_are_never_followed() {
        let holding = scratch("links");
        let downloads = scratch("links-downloads");
        let secret = holding
            .parent()
            .unwrap()
            .join(format!("secret-{}", std::process::id()));
        std::fs::write(&secret, "key").unwrap();
        std::os::unix::fs::symlink(&secret, holding.join("one.iso")).unwrap();
        assert!(arrive(&holding, &downloads, &["one.iso".to_owned()], |_| false).is_err());
        std::fs::create_dir(holding.join("real")).unwrap();
        std::os::unix::fs::symlink(holding.join("real"), holding.join("Dir")).unwrap();
        std::fs::write(holding.join("real/x"), "x").unwrap();
        assert!(arrive(&holding, &downloads, &["Dir/x".to_owned()], |_| false).is_err());
        assert_eq!(std::fs::read_to_string(&secret).unwrap(), "key");
        assert!(
            std::fs::read_dir(&downloads)
                .unwrap()
                .all(|entry| { !entry.unwrap().file_name().to_string_lossy().contains("one") })
        );
        let _ = std::fs::remove_file(secret);
        let _ = std::fs::remove_dir_all(&holding);
        let _ = std::fs::remove_dir_all(&downloads);
    }

    #[test]
    fn one_file_gets_a_free_name() {
        let holding = scratch("one");
        let downloads = scratch("one-downloads");
        std::fs::write(holding.join("linux.iso"), "iso").unwrap();
        std::fs::write(downloads.join("linux.iso"), "older").unwrap();
        let name = arrive(&holding, &downloads, &["linux.iso".to_owned()], |_| false).unwrap();
        assert_eq!(name, "linux (1).iso");
        assert_eq!(
            std::fs::read_to_string(downloads.join("linux.iso")).unwrap(),
            "older"
        );
        let _ = std::fs::remove_dir_all(&holding);
        let _ = std::fs::remove_dir_all(&downloads);
    }
}
