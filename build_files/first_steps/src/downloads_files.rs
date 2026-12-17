// The engine's files: a safe name for what a site sends, a name not taken
// yet in the Downloads folder, the ".part" file while it arrives, its final
// name once it is there, and the room left on the disk. The engine writes
// nowhere else than in that folder and in its own state folder.

use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Longest name kept, in bytes: room for " (99)" and ".part" within the
/// 255 bytes a file system allows
const MOST: usize = 200;
/// Extensions of two words, kept whole when a name gets a number
const DOUBLE: &[&str] = &[".tar.gz", ".tar.xz", ".tar.bz2", ".tar.zst"];

/// A name safe to write in the Downloads folder: only its last part, no
/// control characters, none of the marks that turn text around (an ending
/// that would read as another kind of file), not hidden, no characters a
/// USB stick formatted for Windows refuses, not too long
pub fn clean_name(raw: &str) -> String {
    let last = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let name: String = last
        .chars()
        .filter(|c| !c.is_control() && !sterenn_core::family_board::turns_text(*c))
        .map(|c| if "<>:\"|?*".contains(c) { '_' } else { c })
        .collect();
    let name = name
        .trim()
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' '])
        .to_owned();
    let name = if name.is_empty() {
        "download".to_owned()
    } else {
        name
    };
    shorten(&name)
}

fn shorten(name: &str) -> String {
    if name.len() <= MOST {
        return name.to_owned();
    }
    let (stem, extension) = split(name);
    let extension = if extension.len() <= 16 { extension } else { "" };
    let mut cut = MOST - extension.len();
    while !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    format!("{}{extension}", &stem[..cut])
}

/// ("film", ".mkv"), ("linux", ".tar.xz"), ("README", "")
fn split(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    if let Some(double) = DOUBLE.iter().find(|double| lower.ends_with(*double))
        && name.len() > double.len()
    {
        return name.split_at(name.len() - double.len());
    }
    match name.rfind('.') {
        Some(at) if at > 0 => name.split_at(at),
        _ => (name, ""),
    }
}

/// "film.mkv", then "film (1).mkv", "film (2).mkv"...: the first that is
/// neither in the folder (nor its .part) nor taken by another line
pub fn free_name(folder: &Path, name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, extension) = split(name);
    for n in 0..10_000 {
        let candidate = numbered(name, n);
        let used = taken(&candidate)
            || folder.join(&candidate).symlink_metadata().is_ok()
            || folder
                .join(format!("{candidate}.part"))
                .symlink_metadata()
                .is_ok();
        if !used {
            return candidate;
        }
    }
    format!(
        "{stem} ({}){extension}",
        sterenn_core::downloads_list::now()
    )
}

/// "film.mkv", "film (1).mkv"...
fn numbered(name: &str, n: usize) -> String {
    if n == 0 {
        return name.to_owned();
    }
    let (stem, extension) = split(name);
    format!("{stem} ({n}){extension}")
}

/// The name a site gives in Content-Disposition (filename*, then filename)
pub fn disposition_name(header: &str) -> Option<String> {
    let mut plain = None;
    for param in header.split(';').map(str::trim) {
        let Some((key, value)) = param.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => {
                // UTF-8''name%20with%20spaces
                let value = value.trim().trim_matches('"');
                let (charset, rest) = value.split_once('\'')?;
                let encoded = rest.split_once('\'').map_or(rest, |(_, encoded)| encoded);
                if charset.eq_ignore_ascii_case("utf-8") {
                    return Some(percent_decoded(encoded)).filter(|name| !name.is_empty());
                }
            }
            "filename" => {
                plain = Some(value.trim().trim_matches('"').to_owned()).filter(|n| !n.is_empty());
            }
            _ => {}
        }
    }
    plain
}

/// The last part of a link's path, decoded: "Fedora%2045.iso" gives "Fedora 45.iso"
pub fn link_name(link: &str) -> Option<String> {
    let rest = link.split_once("://").map_or(link, |(_, rest)| rest);
    let path = rest.split(['?', '#']).next()?;
    let (_, path) = path.split_once('/')?;
    let last = path.rsplit('/').next()?;
    Some(percent_decoded(last)).filter(|name| !name.is_empty())
}

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |at: usize| bytes.get(at).and_then(|b| (*b as char).to_digit(16));
        match (bytes[i], hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                out.push((high * 16 + low) as u8);
                i += 3;
            }
            (byte, _, _) => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The Downloads folder, made when it is not there
pub fn ready_folder(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    if !folder.is_dir() {
        return Err(io::Error::other("not a folder"));
    }
    Ok(())
}

/// A new ".part" file: never over a file there, never through a link
pub fn create_part(path: &Path) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .mode(0o644)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
}

/// The ".part" file of a download that goes on: a plain file of ours, not
/// a link put in its place
pub fn open_part(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || meta.permissions().mode() & 0o111 != 0 {
        return Err(io::Error::other("not a plain file"));
    }
    Ok(file)
}

/// The ".part" file gets its final name, never over another file: the
/// name, or the next free one ("film (1).mkv"). Returns the name given.
pub fn finish(
    part: &Path,
    folder: &Path,
    name: &str,
    taken: impl Fn(&str) -> bool,
) -> io::Result<String> {
    for n in 0..1_000 {
        // (its own .part is there: only the final names count)
        let name = numbered(name, n);
        if taken(&name) {
            continue;
        }
        let path = folder.join(&name);
        // A hard link fails when the name is there: no race with another
        // program writing the same name
        match std::fs::hard_link(part, &path) {
            Ok(()) => {
                std::fs::remove_file(part)?;
                return Ok(name);
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            // File systems without hard links (a USB stick in exFAT)
            Err(_) => {
                if path.symlink_metadata().is_ok() {
                    continue;
                }
                std::fs::rename(part, &path)?;
                return Ok(name);
            }
        }
    }
    Err(io::Error::other("no free name"))
}

/// Bytes free for the account, and the disk's size
pub fn space(folder: &Path) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(folder.as_os_str().as_encoded_bytes()).ok()?;
    let mut stat = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is a NUL-terminated string that lives through the call,
    // and stat points to memory statvfs fills when it returns 0
    let done = unsafe { libc::statvfs(path.as_ptr(), stat.as_mut_ptr()) };
    if done != 0 {
        return None;
    }
    // SAFETY: statvfs returned 0, so it filled the whole structure
    let stat = unsafe { stat.assume_init() };
    let unit = stat.f_frsize;
    Some((stat.f_bavail * unit, stat.f_blocks * unit))
}

/// Room kept free on the disk for the rest of the system
pub const MARGIN: u64 = 200_000_000;

/// The bytes missing on the disk for what is left to receive, if any
pub fn missing(folder: &Path, left: u64) -> Option<u64> {
    let (free, _) = space(folder)?;
    let needed = left.saturating_add(MARGIN);
    (free < needed).then(|| needed - free)
}

/// The path of a line's file, checked to be right in its folder
pub fn inside(folder: &Path, name: &str) -> Option<PathBuf> {
    (!name.is_empty() && name == clean_name(name)).then(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("../../.bashrc"), "bashrc");
        assert_eq!(clean_name("C:\\Temp\\x\\report.pdf"), "report.pdf");
        assert_eq!(clean_name(" ..hidden. "), "hidden");
        assert_eq!(clean_name("a\u{7}b\nc.txt"), "abc.txt");
        assert_eq!(clean_name("what?.iso"), "what_.iso");
        assert_eq!(clean_name(""), "download");
        assert_eq!(clean_name("invoice\u{202e}fdp.exe"), "invoicefdp.exe");
        assert_eq!(clean_name("/"), "download");
        assert_eq!(clean_name(".."), "download");
        let long = format!("{}.tar.xz", "é".repeat(300));
        let short = clean_name(&long);
        assert!(short.len() <= MOST && short.ends_with(".tar.xz"));
    }

    #[test]
    fn names_from_the_site() {
        assert_eq!(
            disposition_name(
                "attachment; filename=\"plain.iso\"; filename*=UTF-8''r%C3%A9sum%C3%A9.pdf"
            )
            .as_deref(),
            Some("résumé.pdf")
        );
        assert_eq!(
            disposition_name("attachment; filename=data.csv").as_deref(),
            Some("data.csv")
        );
        assert_eq!(disposition_name("inline").as_deref(), None);
        assert_eq!(
            link_name("https://example.org/a/Fedora%2045.iso?x=1").as_deref(),
            Some("Fedora 45.iso")
        );
        assert_eq!(link_name("https://example.org/").as_deref(), None);
        assert_eq!(link_name("https://example.org").as_deref(), None);
    }

    #[test]
    fn free_names() {
        let folder = std::env::temp_dir().join(format!("sterenn-dl-names-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("film.mkv"), b"").unwrap();
        std::fs::write(folder.join("film (1).mkv.part"), b"").unwrap();
        assert_eq!(free_name(&folder, "film.mkv", |_| false), "film (2).mkv");
        assert_eq!(
            free_name(&folder, "linux.tar.xz", |name| name == "linux.tar.xz"),
            "linux (1).tar.xz"
        );
        assert_eq!(free_name(&folder, "README", |_| false), "README");
        // The final name never replaces a file there
        std::fs::write(folder.join("x.iso.part"), b"new").unwrap();
        std::fs::write(folder.join("x.iso"), b"old").unwrap();
        let name = finish(&folder.join("x.iso.part"), &folder, "x.iso", |_| false).unwrap();
        assert_eq!(name, "x (1).iso");
        assert_eq!(std::fs::read(folder.join("x.iso")).unwrap(), b"old");
        assert_eq!(std::fs::read(folder.join("x (1).iso")).unwrap(), b"new");
        assert!(!folder.join("x.iso.part").exists());
        // Never through a link put in the part's place
        std::os::unix::fs::symlink("/etc/hostname", folder.join("y.part")).unwrap();
        assert!(create_part(&folder.join("y.part")).is_err());
        assert!(open_part(&folder.join("y.part")).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn room() {
        let (free, total) = space(Path::new("/")).unwrap();
        assert!(total >= free && total > 0);
        assert!(missing(Path::new("/"), u64::MAX / 2).is_some());
        assert!(inside(Path::new("/d"), "a.iso").is_some());
        assert!(inside(Path::new("/d"), "../a.iso").is_none());
    }
}
