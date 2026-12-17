// The video tool of Downloads (downloads_tool.rs) is kept in a folder every
// account reads. The children a parent did not allow to save videos
// (Rules::videos) are closed out of it with an ACL: their Downloads already
// says no, this keeps them from running the tool by hand.

use super::run_quiet;
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const FOLDER: &str = "/var/lib/sterenn-video-tool";

/// What was applied: the children closed out, and the folder as it was
/// right after (made again, or its rights changed: applied again)
#[derive(Default)]
pub(super) struct VideoTool {
    closed: BTreeSet<u32>,
    seen: Option<Seen>,
    failing: bool,
}

/// The folder's identity and last change of its inode. Adding a version of
/// the tool changes it too: the ACL is then written again, which is cheap.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Seen {
    dev: u64,
    ino: u64,
    ctime: (i64, i64),
}

fn seen(folder: &Path) -> Option<Seen> {
    let meta = std::fs::symlink_metadata(folder).ok()?;
    meta.is_dir().then(|| Seen {
        dev: meta.dev(),
        ino: meta.ino(),
        ctime: (meta.ctime(), meta.ctime_nsec()),
    })
}

/// The whole ACL: the folder's own rights (tmpfiles.d/sterenn-video-tool.conf),
/// and nothing for each child closed out. Without children, a plain folder.
fn acl(closed: &BTreeSet<u32>) -> String {
    let mut acl = "u::rwx,g::r-x,o::r-x".to_owned();
    for uid in closed {
        acl.push_str(&format!(",u:{uid}:---"));
    }
    acl
}

impl VideoTool {
    /// `closed`: the children who may not save videos, those whose rules
    /// could not be read included
    pub(super) fn apply(&mut self, closed: BTreeSet<u32>) {
        let folder = sterenn_core::host::file(FOLDER);
        self.apply_in(&folder, closed, |args| run_quiet("setfacl", args));
    }

    fn apply_in(
        &mut self,
        folder: &Path,
        closed: BTreeSet<u32>,
        setfacl: impl Fn(&[&str]) -> bool,
    ) {
        // Not there (yet): tmpfiles makes it at boot
        let Some(before) = seen(folder) else {
            self.seen = None;
            return;
        };
        if self.seen == Some(before) && self.closed == closed {
            return;
        }
        // -P: the folder itself, never what a link would point to
        let path = folder.to_string_lossy();
        if setfacl(&["-P", "--set", &acl(&closed), &path]) {
            if self.failing {
                println!("The video tool's folder has its rights again");
            }
            self.failing = false;
            self.seen = seen(folder);
            self.closed = closed;
        } else {
            if !self.failing {
                eprintln!("Could not close the video tool's folder to the children without videos");
            }
            self.failing = true;
            self.seen = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn closes_the_folder_when_needed() {
        let folder = std::env::temp_dir().join(format!("video-tool-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let calls = RefCell::new(Vec::<String>::new());
        let works = |args: &[&str]| {
            calls.borrow_mut().push(args[2].to_owned());
            true
        };
        let mut tool = VideoTool::default();
        // No folder yet: nothing to do
        tool.apply_in(&folder, BTreeSet::from([1001]), works);
        assert!(calls.borrow().is_empty());

        std::fs::create_dir(&folder).unwrap();
        tool.apply_in(&folder, BTreeSet::from([1002, 1001]), works);
        assert_eq!(
            calls.borrow().as_slice(),
            ["u::rwx,g::r-x,o::r-x,u:1001:---,u:1002:---"]
        );
        // Nothing changed: not written again
        tool.apply_in(&folder, BTreeSet::from([1001, 1002]), works);
        assert_eq!(calls.borrow().len(), 1);
        // A child allowed: written without it
        tool.apply_in(&folder, BTreeSet::from([1002]), works);
        assert_eq!(calls.borrow()[1], "u::rwx,g::r-x,o::r-x,u:1002:---");
        // The folder changed (a new version of the tool): written again
        std::fs::create_dir(folder.join("tools")).unwrap();
        tool.apply_in(&folder, BTreeSet::from([1002]), works);
        assert_eq!(calls.borrow().len(), 3);
        // Every child allowed: a plain folder
        tool.apply_in(&folder, BTreeSet::new(), works);
        assert_eq!(calls.borrow()[3], "u::rwx,g::r-x,o::r-x");

        // setfacl fails: tried again at the next tick
        let fails = |_: &[&str]| false;
        tool.apply_in(&folder, BTreeSet::from([1003]), fails);
        assert!(tool.failing);
        tool.apply_in(&folder, BTreeSet::from([1003]), works);
        assert!(!tool.failing);
        assert_eq!(calls.borrow()[4], "u::rwx,g::r-x,o::r-x,u:1003:---");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn closes_the_system_s_folder() {
        let host = crate::tests::family("video-tool");
        host.program("setfacl", "exit 0");
        let folder = host.write(&format!("{FOLDER}/tool"), "");
        VideoTool::default().apply(BTreeSet::from([1001]));
        let set = format!(
            "setfacl -P --set u::rwx,g::r-x,o::r-x,u:1001:--- {}",
            folder.parent().unwrap().display()
        );
        assert!(host.calls().contains(&set), "{:?}", host.calls());
    }
}
