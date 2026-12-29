// Parental controls' service: writes the rules of the browsers on the
// accounts of the children with a web filter (parental_browsers.rs says
// what they are for, and how each browser finds them).

use super::{own_group, write_for};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::Path;
use sterenn_core::acl;
use sterenn_core::host;
use sterenn_core::i18n::tr;
use sterenn_core::parental_browsers::{
    BROWSERS, CHILD_FILE, Family, POLICIES, child_file, rules_folder,
};
use sterenn_core::parental_sites::LOADED_ONLY;

/// Firefox's settings for every account, which a child's start from, and
/// the theme and the extension that they install
const FIREFOX: &str = "/usr/share/sterenn/firefox";
/// Brave has windows that go through Tor, and a VPN
const BRAVE: &str = "com.brave.Browser";

/// Whether the last writing failed, to say it once
#[derive(Default)]
pub(super) struct BrowserRules {
    failing: bool,
}

impl BrowserRules {
    /// `children`: the user ids of those whose browsers have rules. Written
    /// again only when they are not as they should be: a browser that runs
    /// reads its file again when it changes.
    pub(super) fn apply(&mut self, children: &BTreeSet<u32>) {
        let mut problems = Vec::new();
        for browser in BROWSERS {
            let done = match browser.family {
                // (the link of each child leads there, nothing to take away)
                Family::Firefox(_) if children.is_empty() => Ok(()),
                Family::Firefox(name) => firefox_family(name),
                Family::Chromium { folder, .. } => {
                    chromium_family(folder, children, browser.id == BRAVE)
                }
            };
            if let Err(error) = done {
                problems.push(format!("{}: {error}", browser.name));
            }
        }
        if !problems.is_empty() && !self.failing {
            eprintln!(
                "Could not write the browsers' rules ({})",
                problems.join(", ")
            );
        }
        self.failing = !problems.is_empty();
    }
}

/// What the browser says of an extension that it refuses
fn refusal() -> &'static str {
    tr("VPNs are blocked on this account.")
}

/// The policies of a browser made from Firefox: `policies`, those it has on
/// every account, with the child's
fn firefox_policies(mut policies: Value) -> Value {
    let ours = &mut policies["policies"];
    ours["IPProtectionAvailable"] = json!(false);
    ours["Proxy"] = json!({"Mode": "none", "Locked": true});
    ours["DNSOverHTTPS"] = json!({"Enabled": false, "Locked": true});
    // (what a page takes from them is let in, no page of theirs opens)
    ours["WebsiteFilter"] = json!({"Block": LOADED_ONLY.map(|site| format!("*://{site}/*"))});
    // (sites sought elsewhere than the filter says, and Firefox's console and
    // debugger, which could unlock the others. A page's tools stay)
    for (name, value) in [
        ("network.dns.forceResolve", json!("")),
        ("network.dns.mock_HTTPS_RR_domain", json!("")),
        ("network.http.http3.alt-svc-mapping-for-testing", json!("")),
        ("devtools.chrome.enabled", json!(false)),
        ("devtools.debugger.remote-enabled", json!(false)),
    ] {
        ours["Preferences"][name] = json!({"Value": value, "Status": "locked"});
    }
    // (an extension with an entry of its own does not follow the one of all)
    let extensions = &mut ours["ExtensionSettings"];
    if !extensions["*"].is_object() {
        extensions["*"] = json!({});
    }
    for extension in extensions
        .as_object_mut()
        .into_iter()
        .flat_map(|all| all.values_mut())
    {
        extension["blocked_permissions"] = json!(["proxy"]);
        extension["blocked_install_message"] = json!(refusal());
    }
    policies
}

/// The policies of a browser made from Chromium
fn chromium_policies(brave: bool) -> Value {
    let mut policies = json!({
        "ProxySettings": {"ProxyMode": "direct"},
        "DnsOverHttpsMode": "off",
        // (what a page takes from them is let in)
        "URLBlocklist": LOADED_ONLY,
        // (this page puts its own policies in place of these)
        "PolicyTestPageEnabled": false,
        "ExtensionSettings": {
            "*": {
                "blocked_permissions": ["proxy"],
                "blocked_install_message": refusal(),
            },
        },
    });
    if brave {
        policies["TorDisabled"] = json!(true);
        policies["BraveVPNDisabled"] = json!(true);
    }
    policies
}

/// The folder of a browser made from Firefox, which any account can read:
/// only the children's have a link to it
fn firefox_family(name: &str) -> std::io::Result<()> {
    let folder = rules_folder(name);
    let policies = if name == "firefox" {
        let ours = host::file(FIREFOX);
        for file in std::fs::read_dir(&ours)?.flatten() {
            if file.file_type()?.is_file() {
                copy(&file.path(), &folder.join(file.file_name()))?;
            }
        }
        serde_json::from_str(&std::fs::read_to_string(ours.join(POLICIES))?)?
    } else {
        // (Floorp's Flatpak ships these, which this file takes the place of)
        json!({"policies": {"DisableAppUpdate": true, "DontCheckDefaultBrowser": true}})
    };
    let text = firefox_policies(policies).to_string();
    let path = folder.join(POLICIES);
    if std::fs::read_to_string(&path).is_ok_and(|there| there == text) {
        return Ok(());
    }
    write_for(&path, &text, 0o644, "root", None)
}

/// A file as the image has it, copied when it is another one
fn copy(from: &Path, to: &Path) -> std::io::Result<()> {
    let ours = std::fs::read(from)?;
    if std::fs::read(to).is_ok_and(|there| there == ours) {
        return Ok(());
    }
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let new = to.with_extension("tmp");
    std::fs::write(&new, ours)?;
    std::fs::rename(new, to)
}

/// The files of the children in the folder of a browser made from Chromium,
/// and none for the other accounts
fn chromium_family(folder: &str, children: &BTreeSet<u32>, brave: bool) -> std::io::Result<()> {
    let wanted: BTreeSet<_> = children
        .iter()
        .map(|uid| child_file(folder, *uid))
        .collect();
    for file in std::fs::read_dir(host::file(folder))
        .into_iter()
        .flatten()
        .flatten()
    {
        if file.file_name().to_string_lossy().starts_with(CHILD_FILE)
            && !wanted.contains(&file.path())
        {
            std::fs::remove_file(file.path())?;
        }
    }
    let text = chromium_policies(brave).to_string();
    for uid in children {
        let path = child_file(folder, *uid);
        if !for_that_child(&path, *uid)
            || !std::fs::read_to_string(&path).is_ok_and(|there| there == text)
        {
            write_for(&path, &text, MODE, "root", Some(*uid))?;
        }
    }
    Ok(())
}

/// A child's file is root's, and that child's to read: another account that
/// could read it would get its rules
const MODE: u32 = 0o640;

/// Whether a file has the rights that write_for gives it
fn for_that_child(path: &Path, uid: u32) -> bool {
    use std::os::unix::fs::MetadataExt;
    match host::xattr(path, acl::NAME) {
        Some(rights) => rights == acl::with_account(MODE, uid, 4),
        // (no ACLs on this file system)
        None => std::fs::metadata(path).is_ok_and(|about| own_group(uid) == Some(about.gid())),
    }
}

#[cfg(test)]
#[path = "parental_browser_rules_tests.rs"]
mod tests;
