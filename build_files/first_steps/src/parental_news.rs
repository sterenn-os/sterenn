// Parental controls: a word that a child's requests, answers or refusals
// changed (parental_asks.rs writes it, as root). The sessions' agents and
// the service wait on it, rather than read those files again every few
// seconds: nothing wakes while nobody asks for anything.

use std::fs::File;
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::path::Path;
use std::time::Duration;

/// A folder of its own, so that nothing else changes there. Every account
/// can watch it (it holds no name, only "something changed")
pub const DIR: &str = "/run/sterenn/parental-news";
const CHANGED: &str = "changed";

const IN_CLOEXEC: i32 = 0o2_000_000;
const IN_NONBLOCK: i32 = 0o4000;
const IN_ATTRIB: u32 = 0x4;
const IN_CLOSE_WRITE: u32 = 0x8;
const IN_MOVED_TO: u32 = 0x80;
const IN_CREATE: u32 = 0x100;
const IN_DELETE: u32 = 0x200;
const IN_DELETE_SELF: u32 = 0x400;
const IN_ONLYDIR: u32 = 0x0100_0000;
const POLLIN: i16 = 1;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

unsafe extern "C" {
    fn inotify_init1(flags: i32) -> i32;
    fn inotify_add_watch(fd: i32, path: *const std::ffi::c_char, mask: u32) -> i32;
    fn poll(fds: *mut PollFd, nfds: std::ffi::c_ulong, timeout: i32) -> i32;
}

/// Tells the programs waiting (root): the service at its start, then at
/// each request, answer or refusal noted
pub fn tell() {
    tell_in(&crate::host::file(DIR));
}

fn tell_in(dir: &Path) {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    let _ = std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o755)
        .create(dir);
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::write(dir.join(CHANGED), "");
}

/// Folders, watched
pub struct Watch {
    events: File,
}

impl Watch {
    /// None when the folder is not there (the service makes it as it
    /// starts): the caller reads the files again from time to time instead
    pub fn new() -> Option<Watch> {
        Watch::on(&[&crate::host::file(DIR)])
    }

    /// Any folders: those that are not there are left out (None: not one is)
    pub fn on(dirs: &[&Path]) -> Option<Watch> {
        use std::os::unix::ffi::OsStrExt;
        // SAFETY: inotify_init1() takes plain flags
        let fd = unsafe { inotify_init1(IN_CLOEXEC | IN_NONBLOCK) };
        if fd < 0 {
            return None;
        }
        // SAFETY: a descriptor just opened, which nothing else holds: the
        // File owns it and closes it
        let events = unsafe { File::from_raw_fd(fd) };
        let mask = IN_CLOSE_WRITE
            | IN_MOVED_TO
            | IN_CREATE
            | IN_ATTRIB
            | IN_DELETE
            | IN_DELETE_SELF
            | IN_ONLYDIR;
        let mut watched = false;
        for dir in dirs {
            let Ok(path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
                continue;
            };
            // SAFETY: the path is a NUL-terminated string that lives until
            // the call returns
            let wd = unsafe { inotify_add_watch(events.as_raw_fd(), path.as_ptr(), mask) };
            watched |= wd >= 0;
        }
        watched.then_some(Watch { events })
    }

    /// Waits for a change, at most `longest`: true when one came (the
    /// events read are of no use beyond that)
    pub fn wait(&mut self, longest: Duration) -> bool {
        let mut fds = PollFd {
            fd: self.events.as_raw_fd(),
            events: POLLIN,
            revents: 0,
        };
        let millis = i32::try_from(longest.as_millis()).unwrap_or(i32::MAX);
        // SAFETY: one pollfd, which lives until the call returns
        let ready = unsafe { poll(&mut fds, 1, millis) };
        if ready <= 0 {
            if ready < 0 {
                // (a signal: as if the time had passed)
                std::thread::sleep(longest.min(Duration::from_secs(1)));
            }
            return false;
        }
        let mut buffer = [0_u8; 4096];
        while self.events.read(&mut buffer).is_ok_and(|read| read > 0) {}
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The watch falls quiet. A file closed while another test starts a
    /// program is closed for good only once that program has started, so
    /// its event can come a little late: one or two wakes, never more
    fn falls_quiet(watch: &mut Watch) {
        let mut wakes = 0;
        while watch.wait(Duration::from_millis(100)) {
            wakes += 1;
            assert!(wakes < 5, "the events were not read");
        }
    }

    #[test]
    fn a_change_wakes_the_watch() {
        let dir = std::env::temp_dir().join(format!("parental-news-{}", std::process::id()));
        assert!(Watch::on(&[&dir]).is_none());
        tell_in(&dir);
        let mut watch = Watch::on(&[&dir]).expect("no watch");
        falls_quiet(&mut watch);
        tell_in(&dir);
        assert!(watch.wait(Duration::from_secs(5)));
        falls_quiet(&mut watch);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn each_kind_of_change_wakes_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("parental-news-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(CHANGED), "").unwrap();
        // (a file is no folder to watch)
        assert!(Watch::on(&[&dir.join(CHANGED)]).is_none());
        let mut watch = Watch::on(&[&dir]).expect("no watch");
        falls_quiet(&mut watch);
        let woken = |watch: &mut Watch, what: &str| {
            assert!(watch.wait(Duration::from_secs(5)), "{what}");
            falls_quiet(watch);
        };
        // Written (opened and closed, nothing else), moved in, made, its rights
        drop(
            std::fs::OpenOptions::new()
                .write(true)
                .open(dir.join(CHANGED))
                .unwrap(),
        );
        woken(&mut watch, "closed");
        std::fs::write(dir.with_extension("new"), "").unwrap();
        std::fs::rename(dir.with_extension("new"), dir.join("moved")).unwrap();
        woken(&mut watch, "moved in");
        std::fs::create_dir(dir.join("made")).unwrap();
        woken(&mut watch, "made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o750)).unwrap();
        woken(&mut watch, "rights");
        // Many events at once: all read
        for n in 0..300 {
            std::fs::create_dir(dir.join(format!("folder-{n:03}"))).unwrap();
        }
        woken(&mut watch, "many");
        std::fs::remove_dir(dir.join("made")).unwrap();
        woken(&mut watch, "an entry removed");
        std::fs::remove_dir_all(&dir).unwrap();
        woken(&mut watch, "removed");
    }
}
