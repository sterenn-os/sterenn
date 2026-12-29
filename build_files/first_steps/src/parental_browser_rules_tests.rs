// The browsers' rules as the service writes them: what a child's browsers
// get, and that the other accounts keep theirs.

use super::*;
use crate::tests::{family, me, now, set_rules};
use sterenn_core::host::Host;
use sterenn_core::parental_browsers::RULES;
use sterenn_core::parental_rules::Rules;

const BRAVE_FOLDER: &str = "/etc/brave/policies/managed";

/// The settings of the image, for every account
fn image(host: &Host) -> Value {
    let settings =
        include_str!("../../../system_files/usr/share/sterenn/firefox/policies/policies.json");
    host.write(&format!("{FIREFOX}/{POLICIES}"), settings);
    host.write(&format!("{FIREFOX}/sterenn-theme.xpi"), "theme");
    serde_json::from_str(settings).unwrap()
}

fn read(host: &Host, path: &str) -> Value {
    let text = std::fs::read_to_string(host.path(path)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

#[test]
fn a_child_s_firefox_keeps_the_settings_of_every_account() {
    let host = Host::new("rules-firefox");
    let everyone = image(&host);
    let mut rules = BrowserRules::default();
    rules.apply(&BTreeSet::from([1001]));
    let child = read(&host, &format!("{RULES}/firefox/{POLICIES}"));
    for (name, setting) in everyone["policies"].as_object().unwrap() {
        if !["ExtensionSettings", "Preferences"].contains(&name.as_str()) {
            assert_eq!(&child["policies"][name], setting, "{name}");
        }
    }
    let child = &child["policies"];
    // Their preferences too, with those that could change the rules or send
    // a site elsewhere locked
    let mut preferences = everyone["policies"]["Preferences"].clone();
    for (name, value) in [
        ("devtools.chrome.enabled", json!(false)),
        ("devtools.debugger.remote-enabled", json!(false)),
        ("network.dns.forceResolve", json!("")),
        ("network.dns.mock_HTTPS_RR_domain", json!("")),
        ("network.http.http3.alt-svc-mapping-for-testing", json!("")),
    ] {
        preferences[name] = json!({"Value": value, "Status": "locked"});
    }
    assert_eq!(child["Preferences"], preferences);
    assert_eq!(child["IPProtectionAvailable"], false);
    assert_eq!(child["Proxy"], json!({"Mode": "none", "Locked": true}));
    assert_eq!(
        child["DNSOverHTTPS"],
        json!({"Enabled": false, "Locked": true})
    );
    assert_eq!(
        child["WebsiteFilter"],
        json!({"Block": ["*://cdn.jsdelivr.net/*", "*://unpkg.com/*"]})
    );
    // The extensions with a setting of their own follow the rule too, and
    // keep that setting. Nothing says that the others are blocked
    let extensions = child["ExtensionSettings"].as_object().unwrap();
    assert!(extensions.contains_key("*") && extensions.len() > 1);
    for (id, extension) in extensions {
        assert_eq!(extension["blocked_permissions"], json!(["proxy"]), "{id}");
        assert_eq!(
            extension["blocked_install_message"], "VPNs are blocked on this account.",
            "{id}"
        );
        assert!(extension.get("installation_mode").is_none(), "{id}");
        if let Some(before) = everyone["policies"]["ExtensionSettings"][id].as_object() {
            for (name, value) in before {
                assert_eq!(&extension[name], value, "{id}");
            }
        }
    }
    // With the files that they install, and for Zen and Floorp what their
    // own settings say
    assert!(host.exists(&format!("{RULES}/firefox/sterenn-theme.xpi")));
    for name in ["zen", "floorp"] {
        let child = read(&host, &format!("{RULES}/{name}/{POLICIES}"));
        assert_eq!(child["policies"]["DisableAppUpdate"], true);
        assert_eq!(child["policies"]["IPProtectionAvailable"], false);
    }
    assert!(!rules.failing);
    // The files of a newer version of the system take their place
    host.write(&format!("{FIREFOX}/sterenn-theme.xpi"), "newer");
    rules.apply(&BTreeSet::from([1001]));
    let theme = host.path(&format!("{RULES}/firefox/sterenn-theme.xpi"));
    assert_eq!(std::fs::read_to_string(theme).unwrap(), "newer");
}

/// The settings that the other accounts read have no VPN rule
#[test]
fn the_other_accounts_keep_their_vpn_and_extensions() {
    let host = Host::new("rules-adults");
    let everyone = image(&host);
    host.program("getent", "echo root:x:0:");
    let before = host.path(&format!("{FIREFOX}/{POLICIES}"));
    let written = std::fs::metadata(&before).unwrap().modified().unwrap();
    BrowserRules::default().apply(&BTreeSet::from([1001]));
    assert_eq!(
        std::fs::metadata(&before).unwrap().modified().unwrap(),
        written
    );
    let everyone = everyone["policies"].as_object().unwrap();
    for name in [
        "IPProtectionAvailable",
        "Proxy",
        "DNSOverHTTPS",
        "WebsiteFilter",
    ] {
        assert!(!everyone.contains_key(name), "{name}");
    }
    for extension in everyone["ExtensionSettings"].as_object().unwrap().values() {
        assert!(extension.get("blocked_permissions").is_none());
    }
    // Brave, Chrome and Chromium: files that only the child can read, and
    // no other
    for browser in BROWSERS {
        let Family::Chromium { folder, .. } = browser.family else {
            continue;
        };
        let files: Vec<_> = std::fs::read_dir(host.path(folder))
            .unwrap()
            .flatten()
            .map(|file| file.file_name().into_string().unwrap())
            .collect();
        assert_eq!(files, ["zz-sterenn-child-1001.json"], "{}", browser.name);
        let path = format!("{folder}/zz-sterenn-child-1001.json");
        let calls = host.calls();
        assert!(
            calls.contains(&format!("chown 0:0 {path}.tmp")),
            "{calls:?}"
        );
        assert!(calls.contains(&format!("setxattr {} {path}.tmp", acl::NAME)));
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(host.path(&path)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o640);
    }
}

#[test]
fn writes_a_file_for_each_child_and_takes_away_the_others() {
    let host = Host::new("rules-brave");
    image(&host);
    host.program("id", "exit 1");
    let mut rules = BrowserRules::default();
    let file = |uid: u32| format!("{BRAVE_FOLDER}/{CHILD_FILE}{uid}.json");
    // An administrator's own file stays
    let own = host.write(&format!("{BRAVE_FOLDER}/family.json"), "{}");
    // No child with a filter: nothing is written
    rules.apply(&BTreeSet::new());
    assert!(!host.exists(RULES));
    rules.apply(&BTreeSet::from([1001, 1002]));
    let brave = read(&host, &file(1001));
    assert_eq!(brave["TorDisabled"], true);
    assert_eq!(brave["ProxySettings"]["ProxyMode"], "direct");
    assert_eq!(brave["DnsOverHttpsMode"], "off");
    assert_eq!(brave["PolicyTestPageEnabled"], false);
    assert_eq!(
        brave["URLBlocklist"],
        json!(["cdn.jsdelivr.net", "unpkg.com"])
    );
    let all = &brave["ExtensionSettings"]["*"];
    assert_eq!(all["blocked_permissions"], json!(["proxy"]));
    assert!(all.get("installation_mode").is_none());
    let chrome = read(
        &host,
        &format!("/etc/opt/chrome/policies/managed/{CHILD_FILE}1001.json"),
    );
    assert!(chrome["ProxySettings"].is_object() && chrome.get("TorDisabled").is_none());
    assert!(host.exists(&file(1002)));
    // One changed is written again
    std::fs::write(host.path(&file(1001)), "{}").unwrap();
    rules.apply(&BTreeSet::from([1001]));
    assert_eq!(read(&host, &file(1001)), brave);
    assert!(!host.exists(&file(1002)));
    rules.apply(&BTreeSet::new());
    assert!(!host.exists(&file(1001)));
    assert!(own.exists());
    assert!(!rules.failing);
}

#[test]
fn a_file_that_is_right_is_left_alone() {
    let host = Host::new("rules-again");
    image(&host);
    // (the tests' files have no ACL: they are the child's group's then)
    use std::os::unix::fs::MetadataExt;
    let group = std::fs::metadata("/proc/self").unwrap().gid();
    host.program("id", &format!("echo {group}"));
    let mut rules = BrowserRules::default();
    let children = BTreeSet::from([1001]);
    rules.apply(&children);
    let written = host.calls().len();
    rules.apply(&children);
    let again: Vec<_> = host.calls()[written..]
        .iter()
        .filter(|call| !call.starts_with("id "))
        .cloned()
        .collect();
    assert!(again.is_empty(), "{again:?}");
    // The right words in a file that the child cannot read, or that others
    // can: written again
    host.program("id", &format!("echo {}", group + 1));
    let written = host.calls().len();
    rules.apply(&children);
    let again = &host.calls()[written..];
    assert!(
        again.iter().any(|call| call.starts_with("chown ")),
        "{again:?}"
    );
}

#[test]
fn says_once_that_the_rules_could_not_be_written() {
    let host = Host::new("rules-failing");
    // (no settings in the image to start from)
    let mut rules = BrowserRules::default();
    rules.apply(&BTreeSet::from([1001]));
    assert!(rules.failing);
    // The other browsers have theirs
    assert!(host.exists(&format!("{BRAVE_FOLDER}/{CHILD_FILE}1001.json")));
    image(&host);
    rules.apply(&BTreeSet::from([1001]));
    assert!(!rules.failing);
}

/// The service gives them to the children with a web filter, unless a
/// parent let them use VPNs
#[test]
fn only_the_children_with_a_filter_get_them() {
    let host = family("rules-turn");
    image(&host);
    let files = || -> BTreeSet<String> {
        std::fs::read_dir(host.path(BRAVE_FOLDER))
            .into_iter()
            .flatten()
            .flatten()
            .map(|file| file.file_name().into_string().unwrap())
            .collect()
    };
    let named = |uid: u32| format!("{CHILD_FILE}{uid}.json");
    let mut applied = crate::Applied::default();
    crate::tick(&now(), 15, &mut applied);
    assert_eq!(files(), BTreeSet::from([named(me()), named(1003)]));
    set_rules(
        &host,
        "tom",
        &Rules {
            browser_vpns: true,
            ..Rules::default()
        },
    );
    crate::tick(&now(), 15, &mut applied);
    assert_eq!(files(), BTreeSet::from([named(me())]));
    set_rules(
        &host,
        "lea",
        &Rules {
            web_filter: false,
            ..Rules::default()
        },
    );
    crate::tick(&now(), 15, &mut applied);
    assert!(files().is_empty());
}
