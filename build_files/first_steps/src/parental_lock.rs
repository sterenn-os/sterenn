// Parental controls' service: whether the lock screen really runs in a
// child's sessions. A session that says it is locked counts as time used
// unless its lock screen is there and not stopped or frozen.

use std::path::Path;
use sterenn_core::parental_apps;

/// The lock screen, which runs in each session for the whole session and
/// waits for logind's Lock signal (cosmic-greeter's locker, it sets the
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
    locker_among(&parental_apps::processes(uid), |path| {
        std::fs::read_to_string(sterenn_core::host::file(path)).ok()
    })
}

/// The same among processes, their /proc and /sys files read with `read`.
/// Only the system's own program counts: not a copy, nor another program
/// put at its path in a sandbox
fn locker_among(
    processes: &[parental_apps::Process],
    read: impl Fn(&str) -> Option<String>,
) -> bool {
    processes.iter().any(|process| {
        process.exe.as_deref() == Some(Path::new(LOCKER))
            && process.host_program
            && read(&format!("/proc/{}/stat", process.pid)).is_some_and(|s| running(&s))
            && !read(&format!("/proc/{}/cgroup", process.pid)).is_some_and(|c| frozen(&c, &read))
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

    #[test]
    fn the_lock_screen_runs() {
        use parental_apps::Process;
        use std::path::PathBuf;
        let locker = |pid, host_program| Process {
            pid,
            exe: Some(PathBuf::from(LOCKER)),
            host_program,
            ..Process::default()
        };
        let files = |path: &str| match path {
            "/proc/10/stat" => Some("10 (cosmic-greeter) S 1".to_owned()),
            "/proc/11/stat" => Some("11 (cosmic-greeter) T 1".to_owned()),
            "/proc/10/cgroup" | "/proc/11/cgroup" => Some("0::/user.slice/a.scope\n".to_owned()),
            "/sys/fs/cgroup/user.slice/a.scope/cgroup.events" => Some("frozen 0\n".to_owned()),
            _ => None,
        };
        assert!(locker_among(&[locker(10, true)], files));
        // A copy, or another program at its path in a sandbox
        assert!(!locker_among(&[locker(10, false)], files));
        // Stopped, gone meanwhile, another program
        assert!(!locker_among(&[locker(11, true)], files));
        assert!(!locker_among(&[locker(12, true)], files));
        let other = Process {
            exe: Some(PathBuf::from("/usr/bin/sleep")),
            ..locker(10, true)
        };
        assert!(!locker_among(&[other], files));
        assert!(!locker_among(&[], files));
        // Frozen with its control group
        let frozen_group = |path: &str| {
            if path.ends_with("cgroup.events") {
                Some("frozen 1\n".to_owned())
            } else {
                files(path)
            }
        };
        assert!(!locker_among(&[locker(10, true)], frozen_group));
    }
}
