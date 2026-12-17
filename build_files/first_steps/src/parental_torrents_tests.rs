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
fn the_engine_is_its_program_alone() {
    assert!(is_engine(b"/usr/libexec/sterenn-downloads-engine\0"));
    assert!(!is_engine(
        b"/usr/libexec/sterenn-downloads-engine\0--browser\0firefox\0"
    ));
    assert!(!is_engine(b"/usr/libexec/sterenn-downloads\0"));
    assert!(!is_engine(b""));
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
    // Léa may, and her engine runs (another program does not count)
    host.write("/proc/77/cmdline", &format!("{ENGINE}\0"));
    host.write("/proc/78/cmdline", &format!("{ENGINE}\0--browser\0"));
    host.write("/proc/self/cmdline", "");
    stop(&BTreeSet::from([1003]), &children);
    assert_eq!(
        stops(&host),
        ["systemctl stop --no-block sterenn-torrent@1003.service"]
    );
    // Her engine stopped: her service too
    std::fs::remove_file(host.path("/proc/77/cmdline")).unwrap();
    stop(&BTreeSet::from([1003]), &children);
    let mut now = stops(&host)[1..].to_vec();
    now.sort();
    let mut wanted = [
        format!("systemctl stop --no-block sterenn-torrent@{me}.service"),
        "systemctl stop --no-block sterenn-torrent@1003.service".to_owned(),
    ];
    wanted.sort();
    assert_eq!(now, wanted);
}
