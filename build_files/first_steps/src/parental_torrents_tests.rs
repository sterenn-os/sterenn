// A child's torrent service stops once the child may no longer download
// torrents, or once the child's engine is gone.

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
fn the_engine_is_the_system_s_program_alone() {
    let process = |exe: &str, args: &[&str], host_program: bool| Process {
        pid: 1,
        exe: Some(exe.into()),
        exe_owner: Some(0),
        cgroup: String::new(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        host_root: true,
        host_program,
    };
    assert!(engine_among(&[process(ENGINE, &[ENGINE], true)]));
    // Another of its modes, another program that takes its name, or a file
    // at its path in a sandbox
    assert!(!engine_among(&[
        process(ENGINE, &[ENGINE, "--browser", "firefox"], true),
        process("/home/lea/game", &[ENGINE], false),
        process("/usr/bin/sleep", &[ENGINE], true),
        process(ENGINE, &[ENGINE], false),
    ]));
    assert!(!engine_among(&[]));
}

/// From the service's tick: the closed children's services stop, and an
/// allowed child's once its engine is gone
#[test]
fn stops_what_should_not_run() {
    let host = crate::tests::family("torrents");
    let me = crate::tests::me();
    let stops = |host: &sterenn_core::host::Host| -> Vec<String> {
        host.calls()
            .into_iter()
            .filter(|call| call.starts_with("systemctl stop"))
            .collect()
    };
    for uid in [me, 1003] {
        std::fs::create_dir_all(host.path(&format!("/run/sterenn-torrent/{uid}"))).unwrap();
    }
    let children = BTreeSet::from([me, 1003, 1004]);
    // Léa may, but her engine does not run: a program of hers that takes its
    // name does not keep her service
    host.write("/proc/77/cmdline", &format!("{ENGINE}\0"));
    stop(&BTreeSet::from([1003]), &children);
    let mut now = stops(&host);
    now.sort();
    let mut wanted = [
        format!("systemctl stop --no-block sterenn-torrent@{me}.service"),
        "systemctl stop --no-block sterenn-torrent@1003.service".to_owned(),
    ];
    wanted.sort();
    assert_eq!(now, wanted);
}
