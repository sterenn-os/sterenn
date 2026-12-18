// What the service reads of a child's session: its agent, the application
// in front, the missions done and the apps of its own.

use super::*;

#[test]
fn the_apps_of_a_child_s_own_installation() {
    let home = std::env::temp_dir().join(format!("sterenn-own-{}", std::process::id()));
    let apps = home.join(".local/share/flatpak/app");
    for id in ["org.example.Game", "com.example.Draw", "not an id"] {
        std::fs::create_dir_all(apps.join(id)).unwrap();
    }
    assert_eq!(
        own_flatpaks_in(&home),
        ["com.example.Draw", "org.example.Game"]
    );
    // A link on the way: nothing
    std::fs::rename(home.join(".local/share"), home.join("share")).unwrap();
    std::os::unix::fs::symlink(home.join("share"), home.join(".local/share")).unwrap();
    assert!(own_flatpaks_in(&home).is_empty());
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn the_agent_is_the_system_s_program() {
    let process = |exe: &str, args: &[&str], host: bool| parental_apps::Process {
        pid: 1,
        exe: Some(exe.into()),
        exe_owner: Some(0),
        cgroup: String::new(),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        host_root: true,
        host_program: host,
    };
    let parental = "/usr/libexec/sterenn-parental-controls";
    assert!(agent_among(&[process(AGENT, &[parental, "--agent"], true)]));
    // The window, another app of the program, a copy of it, or the same
    // path in a sandbox
    assert!(!agent_among(&[process(
        AGENT,
        &[parental, "--more-time"],
        true
    )]));
    assert!(!agent_among(&[process(
        AGENT,
        &["/usr/libexec/sterenn-tools", "--agent"],
        true
    )]));
    assert!(!agent_among(&[process(
        "/home/lea/agent",
        &[parental, "--agent"],
        true
    )]));
    assert!(!agent_among(&[process(
        AGENT,
        &[parental, "--agent"],
        false
    )]));
    assert!(!agent_among(&[]));
}

use crate::tests::family;

/// The files written so far
fn writes(host: &sterenn_core::host::Host) -> usize {
    host.calls()
        .iter()
        .filter(|call| call.starts_with("chown"))
        .count()
}

/// The application in front, from the agent's file: only fresh, only an
/// app id, never through a link or from a pipe
#[test]
fn the_application_in_front() {
    let host = family("session-focus");
    let focus = format!("/home/lea/{}", parental_rules::FOCUS);
    assert_eq!(focused_app("lea"), None);
    host.write(&focus, "org.example.Game\n");
    assert_eq!(focused_app("lea").as_deref(), Some("org.example.Game"));
    host.write(&focus, "not an id!\n");
    assert_eq!(focused_app("lea"), None);
    // Old: the agent stopped
    let old = std::time::SystemTime::now() - Duration::from_secs(parental_rules::FOCUS_FRESH + 5);
    host.write(&focus, "org.example.Game\n");
    std::fs::File::options()
        .write(true)
        .open(host.path(&focus))
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert_eq!(focused_app("lea"), None);
    // A link, or a folder
    std::fs::remove_file(host.path(&focus)).unwrap();
    let elsewhere = host.write("/home/lea/elsewhere", "org.example.Game\n");
    std::os::unix::fs::symlink(&elsewhere, host.path(&focus)).unwrap();
    assert_eq!(focused_app("lea"), None);
    std::fs::remove_file(host.path(&focus)).unwrap();
    std::fs::create_dir_all(host.path(&focus)).unwrap();
    assert_eq!(focused_app("lea"), None);
    // No such account
    assert_eq!(focused_app("max"), None);
}

/// The missions a child completed are kept for the parents when they
/// change; only the known ones
#[test]
fn the_missions_done() {
    let host = family("session-missions");
    let summary = "/var/lib/sterenn/parental-controls/lea.missions";
    missions_seen("lea");
    assert!(!host.exists(summary));
    let state = format!("/home/lea/{}", sterenn_core::missions_progress::STATE);
    host.write(
        &state,
        r#"{"done": {"polaris-1": 1797520000, "made-up": 1}}"#,
    );
    missions_seen("lea");
    let kept = std::fs::read_to_string(host.path(summary)).unwrap();
    assert!(kept.contains("polaris-1") && !kept.contains("made-up"));
    assert_eq!(
        host.calls().last().unwrap(),
        &format!("chown 0:10 {summary}.tmp")
    );
    // The same: not written again
    let written = writes(&host);
    missions_seen("lea");
    assert_eq!(writes(&host), written);
    // Gone from the child's folder (a link instead): none done
    std::fs::remove_file(host.path(&state)).unwrap();
    std::os::unix::fs::symlink(host.path(summary), host.path(&state)).unwrap();
    missions_seen("lea");
    assert!(
        !std::fs::read_to_string(host.path(summary))
            .unwrap()
            .contains("polaris-1")
    );
    // Cannot be written
    std::fs::remove_file(host.path(&state)).unwrap();
    host.write(&state, r#"{"done": {"polaris-2": 1797520000}}"#);
    std::fs::create_dir_all(host.path(&format!("{summary}.tmp/x"))).unwrap();
    missions_seen("lea");
    assert!(
        !std::fs::read_to_string(host.path(summary))
            .unwrap()
            .contains("polaris-2")
    );
}

/// The apps of a child's own installation are listed for the parents when
/// they change
#[test]
fn lists_the_apps_of_its_own() {
    let host = family("session-own");
    let list = "/var/lib/sterenn/parental-controls/lea.own-flatpaks";
    own_flatpaks_seen("lea");
    assert!(!host.exists(list));
    std::fs::create_dir_all(host.path("/home/lea/.local/share/flatpak/app/org.example.Game"))
        .unwrap();
    own_flatpaks_seen("lea");
    assert_eq!(
        std::fs::read_to_string(host.path(list)).unwrap(),
        r#"["org.example.Game"]"#
    );
    let written = writes(&host);
    own_flatpaks_seen("lea");
    assert_eq!(writes(&host), written);
    // Cannot be written: tried again next time
    std::fs::create_dir_all(host.path("/home/lea/.local/share/flatpak/app/org.example.Draw"))
        .unwrap();
    std::fs::create_dir_all(host.path(&format!("{list}.tmp/x"))).unwrap();
    own_flatpaks_seen("lea");
    assert_eq!(
        std::fs::read_to_string(host.path(list)).unwrap(),
        r#"["org.example.Game"]"#
    );
    // No such account: none
    own_flatpaks_seen("max");
    assert!(!host.exists("/var/lib/sterenn/parental-controls/max.own-flatpaks"));
}
