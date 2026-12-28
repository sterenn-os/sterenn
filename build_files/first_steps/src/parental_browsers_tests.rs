// The rules of the browsers on a child's account: the links the session's
// agent makes, and how a browser that runs without its rules is told.

use super::*;
use crate::host::Host;

const LINK: &str =
    "/home/lea/.local/share/flatpak/extension/org.mozilla.firefox.systemconfig/x86_64/stable";
const UID: u32 = 1001;
/// It has its program at the same place as Chromium
const UNGOOGLED: &str = "io.github.ungoogled_software.ungoogled_chromium";

/// The rules the service wrote, for the three browsers made from Firefox
fn written(host: &Host) {
    for name in ["firefox", "zen", "floorp"] {
        host.write(&format!("{RULES}/{name}/{POLICIES}"), "{}");
    }
}

#[test]
fn links_the_browsers_made_from_firefox_to_their_rules() {
    let host = Host::new("browser-links");
    let home = host.path("/home/lea");
    let link_path = host.path(LINK);
    let target = || std::fs::read_link(&link_path).ok();
    // Nothing written yet: no link that would lead nowhere
    link(&home, true);
    assert!(!home.join(".local").exists());
    written(&host);
    link(&home, true);
    assert_eq!(target(), Some(rules_folder("firefox")));
    for (id, name) in [
        ("app.zen_browser.zen", "zen"),
        ("one.ablaze.floorp", "floorp"),
    ] {
        let link = home.join(format!(
            ".local/share/flatpak/extension/{id}.systemconfig/x86_64/stable"
        ));
        assert_eq!(std::fs::read_link(link).unwrap(), rules_folder(name));
    }
    // Something else in its place: a folder, a file, a link elsewhere
    for other in ["folder", "file", "link", "nothing"] {
        std::fs::remove_file(&link_path).unwrap();
        match other {
            "folder" => std::fs::create_dir_all(link_path.join("policies")).unwrap(),
            "file" => std::fs::write(&link_path, "").unwrap(),
            "link" => std::os::unix::fs::symlink("/home/lea", &link_path).unwrap(),
            _ => {}
        }
        link(&home, true);
        assert_eq!(target(), Some(rules_folder("firefox")), "{other}");
    }
    // No rules any more: our links go, and nothing that is not ours
    link(&home, false);
    assert_eq!(target(), None);
    std::os::unix::fs::symlink("/home/lea", &link_path).unwrap();
    link(&home, false);
    assert_eq!(target(), Some(PathBuf::from("/home/lea")));
    std::fs::remove_file(&link_path).unwrap();
    std::fs::create_dir_all(&link_path).unwrap();
    link(&home, false);
    assert!(link_path.is_dir());
    assert!(host.exists(&format!("{RULES}/firefox/{POLICIES}")));
}

/// A process of a browser in its sandbox, whose root folder is
/// /sandbox/<pid> of the tests' system
fn sandboxed(host: &Host, pid: u32, id: &str, exe: &str, args: &[&str]) -> Process {
    host.write(
        &format!("/sandbox/{pid}/.flatpak-info"),
        &format!(
            "[Instance]\nname=other\nextensions={}\n[Application]\nname={id}\nruntime=x\n[Context]\nname=y\n",
            "x".repeat(8192)
        ),
    );
    std::fs::create_dir_all(host.path(&format!("/proc/{pid}"))).unwrap();
    let _ = std::os::unix::fs::symlink(
        host.path(&format!("/sandbox/{pid}")),
        host.path(&format!("/proc/{pid}/root")),
    );
    Process {
        pid,
        exe: Some(PathBuf::from(exe)),
        args: args.iter().map(|arg| (*arg).to_owned()).collect(),
        ..Process::default()
    }
}

fn hard_link(host: &Host, from: &str, to: &str) {
    let to = host.path(to);
    std::fs::create_dir_all(to.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&to);
    std::fs::hard_link(host.path(from), to).unwrap();
}

fn soft_link(host: &Host, target: &str, link: &str) {
    let link = host.path(link);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(target, link).unwrap();
}

fn found(process: &Process) -> Option<&'static str> {
    without_its_rules(process, UID).map(|browser| browser.name)
}

#[test]
fn a_browser_made_from_firefox_must_see_the_file_of_the_service() {
    let host = Host::new("browser-firefox");
    written(&host);
    let ours = format!("{RULES}/firefox/{POLICIES}");
    let seen = format!("/sandbox/7/app/etc/firefox/{POLICIES}");
    let exe = "/app/lib/firefox/firefox";
    let firefox = sandboxed(&host, 7, "org.mozilla.firefox", exe, &[exe]);
    // The settings of every account, not the child's
    assert_eq!(found(&firefox), Some("Firefox"));
    // The same words in another file
    host.write(&seen, "{}");
    assert_eq!(found(&firefox), Some("Firefox"));
    hard_link(&host, &ours, &seen);
    assert_eq!(found(&firefox), None);
    // Its program started from outside its sandbox has no rules at all
    let outside = Process {
        exe: Some(PathBuf::from(
            "/var/lib/flatpak/app/org.mozilla.firefox/x86_64/stable/0a/files/lib/firefox/firefox",
        )),
        ..Process::default()
    };
    assert_eq!(found(&outside), Some("Firefox"));
}

#[test]
fn firefox_must_not_be_asked_to_be_another_application() {
    let host = Host::new("browser-another-app");
    written(&host);
    let seen = format!("/sandbox/7/app/etc/firefox/{POLICIES}");
    hard_link(&host, &format!("{RULES}/firefox/{POLICIES}"), &seen);
    let exe = "/app/lib/firefox/firefox";
    let started = |args: &[&str]| {
        let args = [&[exe], args].concat();
        found(&sandboxed(&host, 7, "org.mozilla.firefox", exe, &args))
    };
    for usual in [
        &["-contentproc", "-appomni", "omni.ja", "-appDir", "/app"][..],
        &["--new-tab", "https://example.org/?-app"],
        &["app", "override"],
    ] {
        assert_eq!(started(usual), None, "{usual:?}");
    }
    for other in [
        &["-app", "mine.ini"][..],
        &["--override", "mine.ini"],
        &["-P", "me", "-Override=mine.ini"],
    ] {
        assert_eq!(started(other), Some("Firefox"), "{other:?}");
    }
    // The same, asked by a variable. Empty, it asks for nothing
    let environ = "/proc/7/environ";
    let long = "x".repeat(8192);
    host.write(
        environ,
        &format!("LS_COLORS={long}\0XUL_APP_FILE=\0XUL_APP_FILES=x\0"),
    );
    assert_eq!(started(&[]), None);
    for variable in [
        "XUL_APP_FILE=mine.ini",
        "MOZ_DISABLE_NONLOCAL_CONNECTIONS=1",
    ] {
        host.write(environ, &format!("HOME=/home/lea\0{variable}\0"));
        assert_eq!(started(&[]), Some("Firefox"), "{variable}");
    }
    host.write(environ, &"x".repeat(1024 * 1024));
    assert_eq!(started(&[]), Some("Firefox"));
}

#[test]
fn a_copy_of_a_browser_of_the_system_must_not_take_its_place() {
    let host = Host::new("browser-copy");
    written(&host);
    let seen = format!("/sandbox/7/app/etc/firefox/{POLICIES}");
    hard_link(&host, &format!("{RULES}/firefox/{POLICIES}"), &seen);
    let exe = "/app/lib/firefox/firefox";
    let owned = |owner: u32| {
        let firefox = sandboxed(&host, 7, "org.mozilla.firefox", exe, &[exe]);
        found(&Process {
            exe_owner: Some(owner),
            ..firefox
        })
    };
    // Installed for the child alone, by a parent or with their approval
    assert_eq!(owned(UID), None);
    host.write(&format!("{FLATPAKS}/org.mozilla.firefox/current"), "");
    assert_eq!(owned(UID), Some("Firefox"));
    assert_eq!(owned(0), None);
}

#[test]
fn a_browser_made_from_chromium_must_see_the_child_s_file() {
    let host = Host::new("browser-brave");
    let folder = "/etc/brave/policies/managed";
    let file = format!("{CHILD_FILE}{UID}.json");
    host.write(&format!("{folder}/{file}"), "{}");
    let exe = "/app/brave/brave";
    let brave = sandboxed(&host, 8, "com.brave.Browser", exe, &[exe]);
    let inside = |path: &str| format!("/sandbox/8{path}");
    // Started without the folder of the computer
    assert_eq!(found(&brave), Some("Brave"));
    hard_link(
        &host,
        &format!("{folder}/{file}"),
        &inside(&format!("/run/host{folder}/{file}")),
    );
    let link = inside(&format!("{folder}/{file}"));
    soft_link(&host, &format!("/run/host{folder}/{file}"), &link);
    assert_eq!(found(&brave), None);
    // A link that leads to the right file for us, not for the browser
    for wrong in [
        host.path(&format!("{folder}/{file}")).display().to_string(),
        "/proc/self/root/etc".to_owned(),
        file.clone(),
    ] {
        soft_link(&host, &wrong, &link);
        assert_eq!(found(&brave), Some("Brave"), "{wrong}");
    }
    soft_link(
        &host,
        &format!("../../../../run/host{folder}/{file}"),
        &link,
    );
    assert_eq!(found(&brave), None);
    // Another child's file leads nowhere here
    soft_link(
        &host,
        "/run/host/gone.json",
        &inside(&format!("{folder}/{CHILD_FILE}9999.json")),
    );
    assert_eq!(found(&brave), None);
    // A file of the child's own can change what ours says, read before it
    // or after (only root can give one to a child)
    let me = std::fs::metadata("/proc/self").unwrap();
    if std::os::unix::fs::MetadataExt::uid(&me) == 0 {
        for name in ["a.json", "zzz.json"] {
            let own = host.write(&inside(&format!("{folder}/{name}")), "{}");
            std::os::unix::fs::chown(&own, Some(UID), None).unwrap();
            assert_eq!(found(&brave), Some("Brave"), "{name}");
            std::fs::remove_file(own).unwrap();
            assert_eq!(found(&brave), None, "{name}");
        }
    }
    // As many files as are looked at, with the two above, then one more
    for number in 2..=MOST_FILES {
        assert_eq!(found(&brave), None, "{number}");
        let link = inside(&format!("{folder}/{number}.json"));
        soft_link(&host, "/run/host/gone.json", &link);
    }
    assert_eq!(found(&brave), Some("Brave"));
}

#[test]
fn no_option_may_say_where_a_site_is() {
    let host = Host::new("browser-options");
    let folder = "/etc/brave/policies/managed";
    let file = format!("{folder}/{CHILD_FILE}{UID}.json");
    host.write(&file, "{}");
    hard_link(&host, &file, &format!("/sandbox/8{file}"));
    let exe = "/app/brave/brave";
    let started = |args: &[&str]| found(&sandboxed(&host, 8, "com.brave.Browser", exe, args));
    for usual in [
        &[exe, "--no-first-run", "https://example.org/--host-rules=a"][..],
        &["/app/brave/brave --type=renderer --lang=fr --origin-trials"],
    ] {
        assert_eq!(started(usual), None, "{usual:?}");
    }
    for option in [
        &[exe, "--host-resolver-rules=MAP * 192.0.2.1"][..],
        &[exe, " -host-rules=MAP * 192.0.2.1"],
        &["/app/brave/brave --type=utility --host-resolver-rules=MAP * 192.0.2.1"],
    ] {
        assert_eq!(started(option), Some("Brave"), "{option:?}");
    }
}

#[test]
fn only_what_reaches_the_network_needs_the_rules() {
    let host = Host::new("browser-network");
    let network = |pid: &str, name: &str| {
        soft_link(&host, name, &format!("/proc/{pid}/ns/net"));
    };
    network("self", "net:[1]");
    let exe = "/app/brave/brave";
    let brave = sandboxed(&host, 9, "com.brave.Browser", exe, &[exe]);
    network("9", "net:[1]");
    assert_eq!(found(&brave), Some("Brave"));
    // A page's, in its sandbox
    network("9", "net:[2]");
    assert_eq!(found(&brave), None);
    // It has just ended
    network("9", "net:[1]");
    std::fs::remove_file(host.path("/proc/9/root")).unwrap();
    assert_eq!(found(&brave), None);
}

#[test]
fn tells_the_browsers_with_their_program_at_the_same_place() {
    let host = Host::new("browser-places");
    let started = |pid: u32, id: &str, exe: &str| found(&sandboxed(&host, pid, id, exe, &[exe]));
    let chromium = "/app/chromium/chrome";
    assert_eq!(started(10, UNGOOGLED, chromium), None);
    let id = "org.chromium.Chromium";
    assert_eq!(started(11, id, chromium), Some("Chromium"));
    // Any other program
    assert_eq!(started(12, id, "/usr/bin/bash"), None);
}

#[test]
fn links_that_go_round_in_circles_lead_nowhere() {
    let host = Host::new("browser-circles");
    let seen = |path: &str| seen_in(&host.root, Path::new(path));
    soft_link(&host, "/b", "/a");
    soft_link(&host, "/a", "/b");
    assert_eq!(seen("/a"), None);
    assert_eq!(seen("/../x/./y"), Some(host.path("/x/y")));
    // Nor a path too long to be worth following
    let long = "/d".repeat(MOST_STEPS);
    assert_eq!(seen(&long), Some(host.path(&long)));
    assert_eq!(seen(&format!("{long}/d")), None);
}

#[test]
fn the_browsers_whose_vpn_cannot_be_blocked() {
    assert!(without_rules("com.opera.Opera"));
    assert!(without_rules(UNGOOGLED));
    assert!(BROWSERS.iter().all(|browser| !without_rules(browser.id)));
    assert!(!without_rules("org.gnome.Calculator"));
}
