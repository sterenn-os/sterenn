// Downloads' torrents (downloads_torrent_gate.rs): a child's torrent service
// stops as soon as a parent turns torrents off or turns on "Only allowed
// sites". The gate and the unit refuse its next start by themselves; this
// ends the one already running.

use super::run_quiet;
use std::collections::BTreeSet;

/// The children whose torrent service was stopped since they lost the
/// right (stopped again only once they get it back and lose it again)
#[derive(Default)]
pub(super) struct Torrents {
    stopped: BTreeSet<u32>,
}

impl Torrents {
    /// `closed`: the children who may not download torrents, those whose
    /// rules could not be read included
    pub(super) fn apply(&mut self, closed: BTreeSet<u32>) {
        self.apply_with(closed, |args| run_quiet("systemctl", args));
    }

    fn apply_with(&mut self, closed: BTreeSet<u32>, systemctl: impl Fn(&[&str]) -> bool) {
        let mut stopped = BTreeSet::new();
        for uid in closed {
            let unit = format!("sterenn-torrent@{uid}.service");
            // A unit that is not running stops at once, without a word
            if self.stopped.contains(&uid) || systemctl(&["stop", "--no-block", &unit]) {
                stopped.insert(uid);
            } else {
                eprintln!("{unit}: could not stop it, tried again at the next tick");
            }
        }
        self.stopped = stopped;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn stops_once_when_the_right_goes() {
        let calls = RefCell::new(Vec::<String>::new());
        let works = |args: &[&str]| {
            calls.borrow_mut().push(args.join(" "));
            true
        };
        let mut torrents = Torrents::default();
        torrents.apply_with(BTreeSet::from([1001]), works);
        torrents.apply_with(BTreeSet::from([1001]), works);
        assert_eq!(
            *calls.borrow(),
            ["stop --no-block sterenn-torrent@1001.service"]
        );
        // Allowed, then not again: stopped again
        torrents.apply_with(BTreeSet::new(), works);
        torrents.apply_with(BTreeSet::from([1001]), works);
        assert_eq!(calls.borrow().len(), 2);
        // A stop that failed is tried again
        let mut failing = Torrents::default();
        failing.apply_with(BTreeSet::from([1002]), |_| false);
        assert!(failing.stopped.is_empty());
        failing.apply_with(BTreeSet::from([1002]), works);
        assert!(failing.stopped.contains(&1002));
    }
}
