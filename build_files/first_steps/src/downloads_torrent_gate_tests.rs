// The torrent gate, as root: who asks (the kernel says), the parental rule,
// and the one service it starts or stops, the account's own.

use super::*;
use crate::downloads_list as list;
use crate::host::Host;
use std::os::unix::fs::MetadataExt;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;

const LEA: u32 = 1001;
const UNIT: &str = "sterenn-torrent@1001.service";

/// A computer where lea (1001) is a person, with a systemctl that runs
/// `systemctl`
fn computer(name: &str, systemctl: &str) -> Host {
    let host = Host::new(name);
    host.program(
        "getent",
        r#"[ "$2" = 1001 ] && echo 'lea:x:1001:1001:Léa:/var/home/lea:/bin/bash'"#,
    );
    host.program("systemctl", systemctl);
    host
}

/// Lea's parental rules, torrents allowed or not
fn child(torrents: bool) {
    let rules = Rules {
        torrents,
        ..Rules::default()
    };
    let path = crate::parental_rules::config_path("lea");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, rules.to_json()).unwrap();
}

fn refused(error: &str) -> Value {
    json!({ "ok": false, "error": error })
}

#[test]
fn only_people_get_a_service() {
    // root, system accounts and nobody have no torrents
    assert_eq!(user_name(0), None);
    assert_eq!(user_name(999), None);
    assert_eq!(user_name(65534), None);
    assert_eq!(allowed(Some("0")), 1);
    assert_eq!(allowed(Some("not a number")), 1);
    assert_eq!(allowed(None), 1);
    assert_eq!(unit(1001), "sterenn-torrent@1001.service");
}

#[test]
fn a_passwd_line() {
    let line = "lea:x:1001:1001:Léa:/home/lea:/bin/bash\n";
    assert_eq!(entry_name(line, 1001).as_deref(), Some("lea"));
    assert_eq!(entry_name(line, 1002), None);
    assert_eq!(entry_name("", 1001), None);
    assert_eq!(entry_name(":x:1001:1001::/:/bin/sh", 1001), None);
}

#[test]
fn the_parental_rule() {
    assert_eq!(decide(None, false), Permission::Adult);
    // Rules that cannot be read say no
    assert_eq!(decide(None, true), Permission::Off);
    let mut rules = Rules::default();
    assert_eq!(decide(Some(&rules), false), Permission::Off);
    rules.torrents = true;
    assert_eq!(decide(Some(&rules), false), Permission::Child);
    // Never with "Only allowed sites", nor without the app
    rules.only_allowed = true;
    assert_eq!(decide(Some(&rules), false), Permission::Off);
    rules.only_allowed = false;
    rules.apps_enabled = true;
    rules.allowed_apps.clear();
    assert_eq!(decide(Some(&rules), false), Permission::Off);
    rules.allowed_apps.insert(list::APP_ID.to_owned());
    assert_eq!(decide(Some(&rules), false), Permission::Child);
}

#[test]
fn starts_an_adult_s_service() {
    let host = computer("gate-adult", "exit 0");
    assert_eq!(answer(LEA, "start"), json!({ "ok": true }));
    assert_eq!(
        host.calls(),
        [
            "getent passwd 1001".to_owned(),
            format!("systemctl start {UNIT}"),
            format!("systemctl is-active --quiet {UNIT}"),
        ]
    );
    assert_eq!(allowed(Some("1001")), 0);
}

#[test]
fn a_child_s_service_reaches_its_own_filter_only() {
    let host = computer("gate-child", "exit 0");
    child(true);
    assert_eq!(answer(LEA, "start"), json!({ "ok": true }));
    assert_eq!(
        host.calls()[1],
        format!(
            "systemctl set-property --runtime {UNIT} IPAddressAllow= \
             IPAddressAllow=127.0.0.53 127.0.0.54 127.100.3.233"
        )
    );
    assert_eq!(host.calls()[2], format!("systemctl start {UNIT}"));
    assert_eq!(allowed(Some("1001")), 0);
}

#[test]
fn never_starts_what_it_could_not_limit() {
    // set-property refused: the service is not started without its limit
    let host = computer("gate-property", r#"[ "$1" != set-property ]"#);
    child(true);
    assert_eq!(answer(LEA, "start"), refused("failed"));
    assert!(!host.calls().iter().any(|call| call.contains(" start ")));
}

#[test]
fn says_when_the_service_did_not_start() {
    let host = computer("gate-start", r#"[ "$1" != start ]"#);
    assert_eq!(answer(LEA, "start"), refused("failed"));
    assert_eq!(host.calls().len(), 2);
    drop(host);
    let _host = computer("gate-active", r#"[ "$1" != is-active ]"#);
    assert_eq!(answer(LEA, "start"), refused("failed"));
}

#[test]
fn a_child_without_it_gets_nothing() {
    let host = computer("gate-off", "exit 0");
    child(false);
    assert_eq!(answer(LEA, "start"), refused("off"));
    assert_eq!(host.calls(), ["getent passwd 1001"]);
    assert_eq!(allowed(Some("1001")), 1);
    // Rules that cannot be read are no "yes"
    let path = crate::parental_rules::config_path("lea");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    assert_eq!(answer(LEA, "start"), refused("off"));
    assert_eq!(allowed(Some("1001")), 1);
}

#[test]
fn only_accounts_of_this_computer() {
    let host = computer("gate-unknown", "exit 0");
    assert_eq!(answer(1002, "start"), refused("off"));
    assert_eq!(allowed(Some("1002")), 1);
    // root and the system's accounts are not even looked up
    assert_eq!(answer(0, "start"), refused("off"));
    assert_eq!(host.calls(), ["getent passwd 1002", "getent passwd 1002"]);
}

#[test]
fn stops_the_account_s_service_and_nothing_else() {
    let host = computer("gate-stop", "exit 0");
    assert_eq!(answer(LEA, "stop"), json!({ "ok": true }));
    assert_eq!(answer(LEA, "restart"), refused("other"));
    assert_eq!(host.calls(), [format!("systemctl stop --no-block {UNIT}")]);
}

#[test]
fn answers_the_account_at_the_other_end() {
    let host = computer("gate-socket", "exit 0");
    let me = std::fs::metadata(&host.root).unwrap().uid();
    let (socket, _client) = UnixStream::pair().unwrap();
    let ask = |request: &[u8]| {
        let mut out = Vec::new();
        let code = serve(socket.as_raw_fd(), request, &mut out);
        (code, String::from_utf8(out).unwrap())
    };
    assert_eq!(ask(b"stop\nstart\n"), (0, "{\"ok\":true}\n".to_owned()));
    assert_eq!(
        host.calls(),
        [format!(
            "systemctl stop --no-block sterenn-torrent@{me}.service"
        )]
    );
    // One line of 64 bytes at most
    let long = format!("{}stop\n", " ".repeat(64));
    assert_eq!(ask(long.as_bytes()).1, format!("{}\n", refused("other")));
    assert_eq!(ask(b"\xff\n"), (1, String::new()));
    // Without a socket there is nobody to answer
    let file = std::fs::File::open("/dev/null").unwrap();
    assert_eq!(serve(file.as_raw_fd(), &b"stop\n"[..], &mut Vec::new()), 1);
}
