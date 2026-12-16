// Downloads' torrents (downloads_torrent_gate.rs): a child's torrent service
// stops as soon as the child may no longer download torrents. The gate and
// the unit refuse its next start by themselves; this ends the one already
// running, however soon after being allowed it started.

use super::run_quiet;
use std::collections::BTreeSet;
use std::path::Path;

/// `closed`: the children who may not download torrents, those whose rules
/// could not be read included. A service runs while its runtime folder
/// (RuntimeDirectory=) is there; a stop that failed is tried again at the
/// next tick
pub(super) fn stop(closed: &BTreeSet<u32>) {
    stop_with(
        closed,
        |uid| Path::new(&format!("/run/sterenn-torrent/{uid}")).exists(),
        |args| run_quiet("systemctl", args),
    );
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
}
