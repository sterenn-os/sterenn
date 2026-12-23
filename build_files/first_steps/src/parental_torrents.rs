// Downloads' torrents (downloads_torrent_gate.rs): a child's torrent service
// stops as soon as the child may no longer download torrents. The gate and
// the unit refuse its next start by themselves; this ends the one already
// running, however soon after being allowed it started. It also ends an
// allowed child's service that outlives the child's engine: the engine is
// what keeps its limits (nothing sent), the service alone obeys whoever asks.

use super::run_quiet;
use std::collections::BTreeSet;
use std::path::Path;
use sterenn_core::host;
use sterenn_core::parental_apps::{self, Process};

/// Downloads' engine, as its user unit starts it (sterenn-downloads.service)
const ENGINE: &str = "/usr/libexec/sterenn-downloads-engine";

/// `closed`: the children who may not download torrents, those whose rules
/// could not be read included; `children`: every child. A service runs
/// while its runtime folder (RuntimeDirectory=) is there; a stop that
/// failed is tried again at the next tick
pub(super) fn stop(closed: &BTreeSet<u32>, children: &BTreeSet<u32>) {
    let running = |uid: u32| host::file(&format!("/run/sterenn-torrent/{uid}")).exists();
    let mut stopping = closed.clone();
    let open: Vec<u32> = children
        .difference(closed)
        .copied()
        .filter(|&uid| running(uid))
        .collect();
    if !open.is_empty() {
        stopping.extend(
            open.into_iter()
                .filter(|&uid| !engine_among(&parental_apps::processes(uid))),
        );
    }
    stop_with(&stopping, running, |args| run_quiet("systemctl", args));
}

/// Whether an account's engine runs: the system's own program, alone (its
/// other modes take an argument), not another that takes its name
fn engine_among(processes: &[Process]) -> bool {
    processes.iter().any(|process| {
        process.exe.as_deref() == Some(Path::new(ENGINE))
            && process.host_program
            && process.args.len() == 1
    })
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
#[path = "parental_torrents_tests.rs"]
mod tests;
