// Parental controls: what is kept about a child whose account the version
// of the system that runs does not have (accounts_seen.rs). It is set aside
// rather than erased, and comes back with the account. As root.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::accounts_seen::waited;
use crate::host;
use crate::parental_rules::{config_path, kept, valid_user};

/// A folder per child, only root's: account.json, and each file kept under
/// the name of its own folder
const ASIDE: &str = "/var/lib/sterenn/parental-aside";

fn folder(user: &str) -> PathBuf {
    host::file(ASIDE).join(user)
}

/// Where a file is while it is aside
fn place(folder: &Path, file: &Path) -> Option<PathBuf> {
    Some(
        folder
            .join(file.parent()?.file_name()?)
            .join(file.file_name()?),
    )
}

/// Nothing there is fine
fn found(result: io::Result<()>) -> io::Result<()> {
    match result {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Whose files are aside, and since when
struct Account {
    /// None when it was not known: the name is then enough
    uid: Option<u32>,
    since: i64,
}

impl Account {
    fn read(folder: &Path) -> Account {
        let value: Value = fs::read_to_string(folder.join("account.json"))
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Account {
            uid: value["uid"].as_u64().and_then(|uid| uid.try_into().ok()),
            since: value["since"].as_i64().unwrap_or_default(),
        }
    }

    fn write(&self, folder: &Path) -> io::Result<()> {
        let text = json!({"uid": self.uid, "since": self.since}).to_string();
        fs::write(folder.join("account.json"), text)
    }
}

/// Sets aside what is kept about an account. Its rules go last, so that
/// this goes on where it stopped if it is cut short.
pub fn set_aside(user: &str, uid: Option<u32>, now: i64) -> io::Result<()> {
    let folder = folder(user);
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&folder)?;
    Account { uid, since: now }.write(&folder)?;
    for file in kept(user) {
        if let Some(aside) = place(&folder, &file)
            && fs::symlink_metadata(&file).is_ok()
        {
            replace(&file, &aside)?;
        }
    }
    Ok(())
}

/// Moves a file or a folder over what is there
fn replace(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir)?;
    }
    if to.is_dir() {
        fs::remove_dir_all(to)?;
    }
    fs::rename(from, to)
}

/// What became of the files of a child set aside
#[derive(Debug, PartialEq)]
pub enum Aside {
    /// The account is there again, and so are they
    Back,
    /// Erased: waited for long enough, or given rules anew since
    Erased,
}

/// Brings back what was set aside for the accounts there now, and erases
/// what waited too long. `uid`: the user id of an account of the version
/// that runs.
pub fn bring_back(uid: impl Fn(&str) -> Option<u32>, now: i64) -> Vec<(String, io::Result<Aside>)> {
    fs::read_dir(host::file(ASIDE))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|user| valid_user(user))
        .filter_map(|user| {
            let done = one_back(&user, uid(&user), now).transpose()?;
            Some((user, done))
        })
        .collect()
}

fn one_back(user: &str, uid: Option<u32>, now: i64) -> io::Result<Option<Aside>> {
    let folder = folder(user);
    let mut account = Account::read(&folder);
    let theirs = uid.is_some_and(|uid| account.uid.is_none_or(|aside| aside == uid));
    if !theirs {
        let since = account.since;
        if waited(&mut account.since, now) {
            forget(user)?;
            return Ok(Some(Aside::Erased));
        }
        if account.since != since {
            account.write(&folder)?;
        }
        return Ok(None);
    }
    // A parent made rules for this account since: those are the ones
    let anew = fs::symlink_metadata(config_path(user)).is_ok();
    if !anew {
        for file in kept(user) {
            if let Some(aside) = place(&folder, &file)
                && fs::symlink_metadata(&aside).is_ok()
            {
                replace(&aside, &file)?;
            }
        }
    }
    forget(user)?;
    Ok(Some(if anew { Aside::Erased } else { Aside::Back }))
}

/// Erases what is aside for an account
pub fn forget(user: &str) -> io::Result<()> {
    found(fs::remove_dir_all(folder(user)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;

    const NOW: i64 = 1_797_523_200;
    const YEAR: i64 = 365 * 24 * 3600;

    fn child(name: &str) -> Host {
        let host = Host::new(name);
        host.write("/var/lib/sterenn/parental-rules/lea.json", "rules");
        host.write("/var/lib/sterenn/parental-controls/lea.json", "time");
        host.write(
            "/var/lib/sterenn/parental-controls/lea.history/2026-12.json",
            "days",
        );
        host.write("/var/lib/sterenn/parental-rules/tom.json", "his rules");
        host
    }

    fn read(host: &Host, path: &str) -> String {
        fs::read_to_string(host.path(path)).unwrap_or_default()
    }

    #[test]
    fn comes_back_with_the_account() {
        use std::os::unix::fs::PermissionsExt;
        let host = child("aside-back");
        set_aside("lea", Some(1001), NOW).unwrap();
        assert!(!host.exists("/var/lib/sterenn/parental-rules/lea.json"));
        assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.json"));
        assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.history"));
        assert!(host.exists("/var/lib/sterenn/parental-rules/tom.json"));
        let rights = fs::metadata(host.path(ASIDE)).unwrap().permissions().mode();
        assert_eq!(rights & 0o777, 0o700);
        // Not there yet, nor another account of that name
        assert!(bring_back(|_| None, NOW + 60).is_empty());
        assert!(bring_back(|_| Some(1002), NOW + 60).is_empty());
        let back = bring_back(|user| (user == "lea").then_some(1001), NOW + 60);
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].0, "lea");
        assert_eq!(*back[0].1.as_ref().unwrap(), Aside::Back);
        assert_eq!(
            read(&host, "/var/lib/sterenn/parental-rules/lea.json"),
            "rules"
        );
        assert_eq!(
            read(&host, "/var/lib/sterenn/parental-controls/lea.json"),
            "time"
        );
        assert_eq!(
            read(
                &host,
                "/var/lib/sterenn/parental-controls/lea.history/2026-12.json"
            ),
            "days"
        );
        assert!(!host.exists(&format!("{ASIDE}/lea")));
        assert!(bring_back(|_| Some(1001), NOW + 60).is_empty());
    }

    #[test]
    fn rules_made_since_stay() {
        let host = child("aside-anew");
        set_aside("lea", None, NOW).unwrap();
        host.write("/var/lib/sterenn/parental-rules/lea.json", "new rules");
        let done = bring_back(|_| Some(1005), NOW);
        assert_eq!(*done[0].1.as_ref().unwrap(), Aside::Erased);
        assert_eq!(
            read(&host, "/var/lib/sterenn/parental-rules/lea.json"),
            "new rules"
        );
        assert!(!host.exists("/var/lib/sterenn/parental-controls/lea.json"));
        assert!(!host.exists(&format!("{ASIDE}/lea")));
    }

    #[test]
    fn goes_on_after_a_cut() {
        let host = child("aside-cut");
        // The time was set aside, the rules were not
        host.write(
            &format!("{ASIDE}/lea/parental-controls/lea.json"),
            "time before",
        );
        fs::remove_file(host.path("/var/lib/sterenn/parental-controls/lea.json")).unwrap();
        set_aside("lea", Some(1001), NOW).unwrap();
        bring_back(|_| Some(1001), NOW);
        assert_eq!(
            read(&host, "/var/lib/sterenn/parental-controls/lea.json"),
            "time before"
        );
        assert_eq!(
            read(&host, "/var/lib/sterenn/parental-rules/lea.json"),
            "rules"
        );
    }

    #[test]
    fn erased_after_a_long_wait() {
        let host = child("aside-wait");
        set_aside("lea", Some(1001), NOW).unwrap();
        // Read on a wrong clock, or after years off: counted anew
        assert!(bring_back(|_| None, NOW + 3 * YEAR).is_empty());
        assert!(bring_back(|_| None, NOW + 3 * YEAR + 60).is_empty());
        let done = bring_back(|_| None, NOW + 3 * YEAR + YEAR / 2);
        assert_eq!(*done[0].1.as_ref().unwrap(), Aside::Erased);
        assert!(!host.exists(&format!("{ASIDE}/lea")));
        // Nothing else in the folder counts
        host.write(&format!("{ASIDE}/not a name/account.json"), "{}");
        assert!(bring_back(|_| Some(1001), NOW).is_empty());
    }
}
