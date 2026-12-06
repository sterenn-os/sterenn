// Parental controls' service: whether the lock screen really runs in a
// child's sessions. A session that says it is locked counts as time used
// unless its lock screen is there and not stopped or frozen.

use std::path::Path;
use sterenn_core::parental_apps;

/// The lock screen, which runs in each session for the whole session and
/// waits for logind's Lock signal (cosmic-greeter's locker; it sets the
/// LockedHint, see build_files/greeter/user-switch.patch)
const LOCKER: &str = "/usr/bin/cosmic-greeter";

/// Whether a /proc/<pid>/stat line is that of a process that runs: not
/// stopped (SIGSTOP), traced or ended
fn running(stat: &str) -> bool {
    // The state comes after the program name, which is in parentheses and
    // may hold spaces and parentheses itself
    stat.rsplit_once(')')
        .and_then(|(_, rest)| rest.trim_start().chars().next())
        .is_some_and(|state| !matches!(state, 'T' | 't' | 'Z' | 'X' | 'x'))
}

/// Whether a process's control group, from /proc/<pid>/cgroup, is frozen
/// (cgroup.events says so, also when a parent group is): its processes then
/// look asleep, not stopped
fn frozen(cgroup: &str, events: impl FnOnce(&str) -> Option<String>) -> bool {
    cgroup
        .lines()
        .find_map(|line| line.strip_prefix("0::"))
        .and_then(|path| events(&format!("/sys/fs/cgroup{}/cgroup.events", path.trim_end())))
        .is_some_and(|events| events.lines().any(|line| line.trim() == "frozen 1"))
}

/// Whether the lock screen runs in an account's sessions
pub(super) fn locker_running(uid: u32) -> bool {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    parental_apps::processes(uid).into_iter().any(|process| {
        process.exe.as_deref() == Some(Path::new(LOCKER))
            && read(&format!("/proc/{}/stat", process.pid)).is_some_and(|s| running(&s))
            && !read(&format!("/proc/{}/cgroup", process.pid)).is_some_and(|c| frozen(&c, read))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_runs() {
        assert!(running("1234 (cosmic-greeter) S 1 1234 1234 0 -1"));
        assert!(running("1234 (cosmic-greeter) R 1 1234"));
        // Stopped (kill -STOP), traced, ended
        assert!(!running("1234 (cosmic-greeter) T 1 1234"));
        assert!(!running("1234 (cosmic-greeter) t 1 1234"));
        assert!(!running("1234 (cosmic-greeter) Z 1 1234"));
        // A program name with spaces and parentheses
        assert!(!running("99 (a) b) T 1"));
        assert!(running("99 (my (game)) S 1"));
        assert!(!running(""));
        // Frozen with its control group: it looks asleep, it does not run
        let cgroup = "0::/user.slice/user-1001.slice/session-3.scope\n";
        let events = |state: &'static str| {
            move |path: &str| {
                assert_eq!(
                    path,
                    "/sys/fs/cgroup/user.slice/user-1001.slice/session-3.scope/cgroup.events"
                );
                Some(format!("populated 1\nfrozen {state}\n"))
            }
        };
        assert!(frozen(cgroup, events("1")));
        assert!(!frozen(cgroup, events("0")));
        assert!(!frozen(cgroup, |_| None));
        assert!(!frozen("", |_| panic!("no group to read")));
    }
}
