// Downloads' torrents (downloads_torrent_gate.rs): a child's torrent service
// stops as soon as the child may no longer download torrents. The gate and
// the unit refuse its next start by themselves; this ends the one already
// running, however soon after being allowed it started. It also ends an
// allowed child's service that outlives the child's engine: the engine is
// what keeps its limits (nothing sent), the service alone obeys whoever asks.

use super::run_quiet;
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

/// Downloads' engine, as its user unit starts it (sterenn-downloads.service)
const ENGINE: &str = "/usr/libexec/sterenn-downloads-engine";

/// `closed`: the children who may not download torrents, those whose rules
/// could not be read included; `children`: every child. A service runs
/// while its runtime folder (RuntimeDirectory=) is there; a stop that
/// failed is tried again at the next tick
pub(super) fn stop(closed: &BTreeSet<u32>, children: &BTreeSet<u32>) {
    let running = |uid: u32| Path::new(&format!("/run/sterenn-torrent/{uid}")).exists();
    let mut stopping = closed.clone();
    let open: Vec<u32> = children
        .difference(closed)
        .copied()
        .filter(|&uid| running(uid))
        .collect();
    if !open.is_empty() {
        let engines = engine_uids();
        stopping.extend(open.into_iter().filter(|uid| !engines.contains(uid)));
    }
    stop_with(&stopping, running, |args| run_quiet("systemctl", args));
}

/// The accounts whose engine runs: a process of that program alone (its
/// other modes take an argument), and the owner of its /proc folder
fn engine_uids() -> BTreeSet<u32> {
    let mut uids = BTreeSet::new();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Ok(cmdline) = std::fs::read(entry.path().join("cmdline")) else {
            continue;
        };
        if is_engine(&cmdline)
            && let Ok(data) = std::fs::metadata(entry.path())
        {
            uids.insert(data.uid());
        }
    }
    uids
}

fn is_engine(cmdline: &[u8]) -> bool {
    let mut words = cmdline
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty());
    words.next() == Some(ENGINE.as_bytes()) && words.next().is_none()
}

fn stop_with(
    closed: &BTreeSet<u32>,
    running: impl Fn(u32) -> bool,
    systemctl: impl Fn(&[&str]) -> bool,
) {
    for &uid in closed.iter().filter(|&&uid| running(uid)) {
        let unit = format!("sterenn-torrent@{uid}.service");
        if !systemctl(&["stop", "--no-block", &unit]) {
            eprintln!(
                "A child's torrent service could not be stopped, tried again at the next tick"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn stops_the_running_ones() {
        let calls = RefCell::new(Vec::<String>::new());
        let works = |args: &[&str]| {
            calls.borrow_mut().push(args.join(" "));
            true
        };
        // 1001 runs, 1002 does not
        stop_with(&BTreeSet::from([1001, 1002]), |uid| uid == 1001, works);
        assert_eq!(
            *calls.borrow(),
            ["stop --no-block sterenn-torrent@1001.service"]
        );
        // Nobody closed: nothing stopped
        stop_with(&BTreeSet::new(), |_| true, works);
        assert_eq!(calls.borrow().len(), 1);
    }

    #[test]
    fn the_engine_is_its_program_alone() {
        assert!(is_engine(b"/usr/libexec/sterenn-downloads-engine\0"));
        assert!(!is_engine(
            b"/usr/libexec/sterenn-downloads-engine\0--browser\0firefox\0"
        ));
        assert!(!is_engine(b"/usr/libexec/sterenn-downloads\0"));
        assert!(!is_engine(b""));
    }
}
