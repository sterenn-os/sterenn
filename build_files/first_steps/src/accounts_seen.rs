// The accounts of each version of the system. Every version installed has
// its own /etc, so its own accounts, while /var is the same whichever
// starts: an account made since the last update does not exist in the
// version before it. The Family folder's service notes here the accounts it
// sees (family_folder.rs, as root), so that what /var keeps for one is
// erased when it was removed, not when another version starts.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use crate::accounts::Person;
use crate::host;
use crate::state_files;

const FILE: &str = "/var/lib/sterenn/accounts.json";
/// The version of its format (state_files.rs). 2: `since`
const FORMAT: u64 = 2;
/// How long an account of another version is waited for, in seconds
const WAIT: i64 = 180 * 24 * 3600;

#[derive(Clone, Debug, PartialEq)]
struct Seen {
    uid: u32,
    /// The version it was last seen in (see running)
    version: String,
    /// Since when it is not there, in seconds since 1970
    missing: Option<i64>,
    /// When this name was last free: later than all that an account of the
    /// same name, removed since, has left. None: never seen free
    since: Option<i64>,
    /// Its home folder (see folder_id): the same one under another name is
    /// the same account, renamed. None: not known
    home: Option<String>,
    /// The names it had before
    was: BTreeSet<String>,
    /// For one whose home folder was not there yet (see Awaited)
    awaited: Option<Awaited>,
}

/// usermod gives an account its new name before it moves its home folder:
/// one noted in between is the account that had its user id just before if
/// the folder of that one becomes its own
#[derive(Clone, Debug, PartialEq)]
struct Awaited {
    /// That folder (see folder_id)
    home: String,
    /// The names of that account
    names: BTreeSet<String>,
}

impl Seen {
    /// Whether an account there now is this one, whatever it is called
    fn is(&self, person: &Person) -> bool {
        self.uid == person.uid && self.home.is_some() && self.home == home_id(person)
    }

    /// What to keep of this account, noted as `user`, to recognize it under
    /// another name: its home folder and its names
    fn awaited_after(&self, user: &str) -> Option<Awaited> {
        let mut awaited = self.awaited.clone().or_else(|| {
            Some(Awaited {
                home: self.home.clone()?,
                names: self.was.clone(),
            })
        })?;
        awaited.names.insert(user.to_owned());
        Some(awaited)
    }
}

impl Awaited {
    fn from_value(value: &Value) -> Option<Awaited> {
        Some(Awaited {
            home: value["home"].as_str()?.to_owned(),
            names: names(&value["names"]),
        })
    }
}

/// An account that is gone (see Accounts::gone)
pub struct Gone<'a> {
    pub user: &'a str,
    pub uid: u32,
    /// Its home folder (see folder_id). None: not known, or someone's
    home: Option<&'a str>,
    /// Whether another account has its user id now
    pub taken: bool,
}

impl Gone<'_> {
    /// Whether a folder was its home
    pub fn lived_in(&self, folder: &Path) -> bool {
        self.home.is_some() && folder_id(folder).as_deref() == self.home
    }
}

/// The accounts seen, by name
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Accounts(BTreeMap<String, Seen>);

/// See Accounts::mark
pub type Mark = (Option<i64>, String);

/// The version that runs, told by its /etc: a folder of its own, made with
/// the version
fn running() -> String {
    folder_id(&host::file("/etc")).unwrap_or_default()
}

/// A folder, whatever its name: its number and when it was made
fn folder_id(path: &Path) -> Option<String> {
    let number = std::fs::metadata(path).ok()?.ino();
    Some(format!("{number}-{}", made(path).unwrap_or(0)))
}

/// When a folder was made, in seconds since 1970
pub fn made(path: &Path) -> Option<i64> {
    let made = std::fs::metadata(path).ok()?.created().ok()?;
    i64::try_from(made.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()
}

fn home_id(person: &Person) -> Option<String> {
    folder_id(&host::file(&person.home))
}

/// A list of account names
fn names(value: &Value) -> BTreeSet<String> {
    let names = value.as_array().into_iter().flatten();
    names
        .filter_map(|name| Some(name.as_str()?.to_owned()))
        .collect()
}

fn path() -> PathBuf {
    host::file(FILE)
}

/// A second copy, read when the first one is damaged. Without either, what
/// an account that waits left behind would be erased
fn copy() -> PathBuf {
    path().with_extension("json.bak")
}

/// Whether what waits since `since` has waited long enough. A date after
/// now, or much too old, was read on a wrong clock (or the computer stayed
/// off): it counts from now.
pub fn waited(since: &mut i64, now: i64) -> bool {
    let time = now.saturating_sub(*since);
    if !(0..=2 * WAIT).contains(&time) {
        *since = now;
        return false;
    }
    time > WAIT
}

impl Accounts {
    pub fn load() -> Accounts {
        [path(), copy()]
            .iter()
            .find_map(|path| Accounts::from_json(&std::fs::read_to_string(path).ok()?))
            .unwrap_or_default()
    }

    /// None for a damaged file
    fn from_json(text: &str) -> Option<Accounts> {
        let value: Value = serde_json::from_str(text).ok()?;
        let accounts = value["accounts"].as_object()?;
        Some(Accounts(
            accounts
                .iter()
                .filter_map(|(user, seen)| {
                    let seen = Seen {
                        uid: u32::try_from(seen["uid"].as_u64()?).ok()?,
                        version: seen["version"].as_str()?.to_owned(),
                        missing: seen["missing"].as_i64(),
                        since: seen["since"].as_i64(),
                        home: seen["home"].as_str().map(str::to_owned),
                        was: names(&seen["was"]),
                        awaited: Awaited::from_value(&seen["awaited"]),
                    };
                    Some((user.clone(), seen))
                })
                .collect(),
        ))
    }

    fn to_json(&self) -> String {
        let accounts: serde_json::Map<String, Value> = self
            .0
            .iter()
            .map(|(user, seen)| {
                let mut value = json!({"uid": seen.uid, "version": seen.version});
                if let Some(missing) = seen.missing {
                    value["missing"] = json!(missing);
                }
                if let Some(since) = seen.since {
                    value["since"] = json!(since);
                }
                if let Some(home) = &seen.home {
                    value["home"] = json!(home);
                }
                if !seen.was.is_empty() {
                    value["was"] = json!(seen.was);
                }
                if let Some(Awaited { home, names }) = &seen.awaited {
                    value["awaited"] = json!({"home": home, "names": names});
                }
                (user.clone(), value)
            })
            .collect();
        json!({"v": FORMAT, "accounts": accounts}).to_string()
    }

    /// Writes them when they changed since `before`
    pub fn save(&self, before: &Accounts) -> std::io::Result<()> {
        if self == before {
            return Ok(());
        }
        let path = path();
        if state_files::newer_on_disk(&path, "v", FORMAT) {
            return Ok(());
        }
        let text = self.to_json();
        // (it names the accounts removed: not for everyone)
        state_files::write_for_admins(&path, &text)?;
        state_files::write_for_admins(&copy(), &text)
    }

    /// The same once the accounts of the version that runs are `people`.
    /// One that waits is forgotten after WAIT, or once its user id is
    /// another account's: nothing of it may be found by that one.
    pub fn with(&self, people: &[Person], now: i64) -> Accounts {
        let version = running();
        let mut accounts = self.0.clone();
        accounts.retain(|user, seen| {
            let there = people.iter().any(|p| p.user == *user);
            if !there && seen.missing.is_none() && seen.version == version {
                // Removed: its name is free
                seen.since = Some(now);
            }
            people.iter().all(|p| p.user == *user || p.uid != seen.uid)
                && !waited(seen.missing.get_or_insert(now), now)
        });
        for person in people {
            let known = accounts
                .get(&person.user)
                .filter(|seen| seen.uid == person.uid);
            let since = match known {
                // A home folder made while it was not there: another
                // account's, whose removal was not seen
                Some(seen) => seen.since.or_else(|| {
                    let missing = self.0.get(&person.user)?.missing?;
                    (missing < made(&host::file(&person.home))?).then_some(missing)
                }),
                // (the accounts there when this file is first written: not
                // known)
                None if self.0.is_empty() => None,
                _ => Some(now),
            };
            let mut was = known.map(|seen| seen.was.clone()).unwrap_or_default();
            for (user, seen) in self.0.iter().filter(|(_, seen)| seen.is(person)) {
                was.insert(user.clone());
                was.extend(seen.was.iter().cloned());
            }
            let home = home_id(person);
            // (another version's account with this user id is another one)
            let mut awaited = self
                .0
                .iter()
                .filter(|(_, seen)| seen.missing.is_none() && seen.version == version)
                .find(|(_, seen)| seen.uid == person.uid)
                .and_then(|(user, seen)| seen.awaited_after(user));
            if home.is_some() {
                let same = awaited.take().filter(|a| Some(&a.home) == home.as_ref());
                was.extend(same.into_iter().flat_map(|awaited| awaited.names));
            }
            let seen = Seen {
                uid: person.uid,
                version: version.clone(),
                missing: None,
                since,
                home,
                was,
                awaited,
            };
            accounts.insert(person.user.clone(), seen);
        }
        // A name is no longer a former one once an account has it
        let names: BTreeSet<String> = accounts.keys().cloned().collect();
        for seen in accounts.values_mut() {
            seen.was.retain(|name| !names.contains(name));
            if let Some(awaited) = &mut seen.awaited {
                awaited.names.retain(|name| !names.contains(name));
            }
        }
        Accounts(accounts)
    }

    /// What an account that is not there now is called since an
    /// administrator renamed it, among `people`
    pub fn renamed<'a>(&self, user: &str, people: &'a [Person]) -> Option<&'a str> {
        people
            .iter()
            .find(|person| match self.0.get(user) {
                Some(seen) => seen.is(person),
                None => self.0.get(&person.user).is_some_and(|now| {
                    let there = |awaited: &Awaited| {
                        awaited.names.contains(user)
                            && home_id(person).as_ref() == Some(&awaited.home)
                    };
                    now.uid == person.uid
                        && (now.was.contains(user) || now.awaited.as_ref().is_some_and(there))
                }),
            })
            .map(|person| person.user.as_str())
    }

    /// Whether an account that is not there now was removed from the
    /// version that runs. False for one of another version, or never seen.
    pub fn removed(&self, user: &str) -> bool {
        self.0
            .get(user)
            .is_some_and(|seen| seen.version == running())
    }

    /// The accounts seen that `now`, the same once the accounts are
    /// `people` (see with), neither has nor waits for
    pub fn gone(&self, people: &[Person], now: &Accounts) -> Vec<Gone<'_>> {
        self.0
            .iter()
            .filter_map(|(user, seen)| {
                // (usermod gives an account another user id, then its files)
                let lives_there = |p: &Person| seen.home.is_some() && home_id(p) == seen.home;
                let lived_in = people.iter().any(lives_there);
                let mut theirs = people.iter().filter(|p| p.uid == seen.uid).peekable();
                let taken = theirs.peek().is_some();
                let gone = if taken {
                    // (one with no home folder yet: maybe this one, which
                    // usermod is renaming)
                    let another = |person: &Person| {
                        person.user != *user
                            && seen.home.is_some()
                            && home_id(person).is_some_and(|home| Some(home) != seen.home)
                    };
                    theirs.all(another)
                } else {
                    !lived_in && !now.waiting().any(|(name, _)| name == user)
                };
                gone.then(|| Gone {
                    user,
                    uid: seen.uid,
                    home: seen.home.as_deref().filter(|_| !lived_in),
                    taken,
                })
            })
            .collect()
    }

    /// The accounts of another version, waited for: names and user ids
    pub fn waiting(&self) -> impl Iterator<Item = (&str, u32)> {
        let version = running();
        self.0
            .iter()
            .filter(move |(_, seen)| seen.missing.is_some() && seen.version != version)
            .map(|(user, seen)| (user.as_str(), seen.uid))
    }

    /// When an account's name was last free, if it was seen: what is older
    /// under that name is another account's
    pub fn since(&self, user: &str) -> Option<i64> {
        self.0.get(user).and_then(|seen| seen.since)
    }

    /// What tells an account from the next one with its name: when the name
    /// was last free, and the home folder. None while they are not there
    pub fn mark(&self, user: &str) -> Option<Mark> {
        let seen = self.0.get(user).filter(|seen| seen.missing.is_none())?;
        Some((seen.since, seen.home.clone()?))
    }

    /// The user id of an account, there or not
    pub fn uid(&self, user: &str) -> Option<u32> {
        self.0.get(user).map(|seen| seen.uid)
    }
}

/// Starts another version of the test's computer: its /etc is another
/// folder, kept under `name` while it does not run
#[cfg(any(test, feature = "stand-in"))]
#[allow(clippy::unwrap_used, reason = "only in tests")]
pub fn start_version(host: &host::Host, running: &str, name: &str) {
    let etc = host.path("/etc");
    if etc.exists() {
        std::fs::rename(&etc, host.path(&format!("/etc-{running}"))).unwrap();
    }
    let other = host.path(&format!("/etc-{name}"));
    if other.exists() {
        std::fs::rename(other, etc).unwrap();
    } else {
        std::fs::create_dir_all(etc).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;
    use std::os::unix::fs::PermissionsExt;

    const NOW: i64 = 1_797_523_200;

    fn people(list: &[(&str, u32)]) -> Vec<Person> {
        list.iter()
            .map(|(user, uid)| Person {
                user: (*user).to_owned(),
                uid: *uid,
                gid: *uid,
                home: format!("/home/{user}"),
            })
            .collect()
    }

    #[test]
    fn an_account_of_another_version_waits() {
        let host = Host::new("accounts-versions");
        start_version(&host, "", "new");
        let before = Accounts::load();
        let new = before.with(&people(&[("marie", 1000), ("lea", 1001)]), NOW);
        new.save(&before).unwrap();
        assert_eq!(Accounts::load(), new);
        for file in [path(), copy()] {
            let mode = std::fs::metadata(file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o640);
        }
        let given = |call: &&String| call.starts_with("chown -:10 ");
        assert_eq!(host.calls().iter().filter(given).count(), 2);
        // The version before, without Léa
        start_version(&host, "new", "old");
        let old = new.with(&people(&[("marie", 1000)]), NOW + 60);
        old.save(&new).unwrap();
        let old = Accounts::load();
        assert!(!old.removed("lea"));
        assert_eq!(old.waiting().collect::<Vec<_>>(), [("lea", 1001)]);
        assert_eq!(old.uid("lea"), Some(1001));
        // Back in the newer one, which has her
        start_version(&host, "old", "new");
        let back = old.with(&people(&[("marie", 1000), ("lea", 1001)]), NOW + 120);
        assert_eq!(back.waiting().count(), 0);
        // Removed there
        let removed = back.with(&people(&[("marie", 1000)]), NOW + 180);
        assert!(removed.removed("lea") && removed.waiting().count() == 0);
        // Never seen: not known to be removed
        assert!(!removed.removed("tom") && removed.uid("tom").is_none());
    }

    /// Who is gone, with the folder that was their home, and whether
    /// another account has their user id
    #[test]
    fn a_gone_account_is_neither_renamed_nor_waited_for() {
        let host = Host::new("accounts-gone");
        start_version(&host, "", "new");
        for user in ["lea", "tom", "max"] {
            std::fs::create_dir_all(host.path(&format!("/home/{user}"))).unwrap();
        }
        let all = people(&[("lea", 1001), ("tom", 1002)]);
        let seen = Accounts::default().with(&all, NOW);
        let gone = |seen: &Accounts, list: &[(&str, u32)]| {
            let of = |gone: &Gone| (gone.user.to_owned(), gone.uid, gone.taken);
            let list = people(list);
            let now = seen.with(&list, NOW + 60);
            seen.gone(&list, &now).iter().map(of).collect::<Vec<_>>()
        };
        let tom = |taken| vec![("tom".to_owned(), 1002, taken)];
        assert_eq!(gone(&seen, &[("lea", 1001), ("tom", 1002)]), []);
        assert_eq!(gone(&seen, &[("lea", 1001)]), tom(false));
        assert_eq!(gone(&seen, &[("lea", 1001), ("max", 1002)]), tom(true));
        let left = people(&[("lea", 1001)]);
        let now = seen.with(&left, NOW + 60);
        let removed = &seen.gone(&left, &now)[0];
        assert!(removed.lived_in(&host.path("/home/tom")));
        assert!(!removed.lived_in(&host.path("/home/max")));
        // Renamed: before its folder moves, then after
        let renamed = [("lea", 1001), ("alex", 1002)];
        assert_eq!(gone(&seen, &renamed), []);
        std::fs::rename(host.path("/home/tom"), host.path("/home/alex")).unwrap();
        assert_eq!(gone(&seen, &renamed), []);
        // Given another user id
        assert_eq!(gone(&seen, &[("lea", 1001), ("alex", 1003)]), []);
        // Of another version: waited for half a year, unless its user id is
        // given
        start_version(&host, "new", "old");
        assert_eq!(gone(&seen, &[("lea", 1001)]), []);
        let waiting = seen.with(&left, NOW - WAIT);
        assert_eq!(gone(&waiting, &[("lea", 1001)]), tom(false));
        assert_eq!(gone(&seen, &[("lea", 1001), ("max", 1002)]), tom(true));
    }

    #[test]
    fn an_account_is_not_waited_for_forever() {
        let host = Host::new("accounts-wait");
        start_version(&host, "", "new");
        let new = Accounts::default().with(&people(&[("lea", 1001)]), NOW);
        start_version(&host, "new", "old");
        let old = new.with(&[], NOW);
        assert_eq!(old.with(&[], NOW + WAIT).waiting().count(), 1);
        assert_eq!(old.with(&[], NOW + WAIT + 1), Accounts::default());
        // Its user id given to another account
        let taken = old.with(&people(&[("tom", 1001)]), NOW);
        assert!(taken.uid("lea").is_none() && taken.waiting().count() == 0);
        // Another user id under its name: the new account's
        let again = old.with(&people(&[("lea", 1002)]), NOW);
        assert_eq!(again.uid("lea"), Some(1002));
    }

    /// Since when each account has its name, whatever the others did with it
    #[test]
    fn a_name_given_again() {
        let host = Host::new("accounts-again");
        start_version(&host, "", "new");
        let there = people(&[("marie", 1000), ("lea", 1001)]);
        let first = Accounts::default().with(&there, NOW);
        // (there before this was noted: not known)
        assert_eq!((first.since("marie"), first.since("lea")), (None, None));
        let same = first.with(&there, NOW + 5);
        assert_eq!(same, first);
        let more = people(&[("marie", 1000), ("lea", 1001), ("tom", 1002)]);
        let made = first.with(&more, NOW + 10);
        assert_eq!(
            (made.since("tom"), made.since("lea")),
            (Some(NOW + 10), None)
        );
        // Removed, and made again with the same user id
        let removed = made.with(&there, NOW + 20).with(&there, NOW + 30);
        let again = removed.with(&more, NOW + 40);
        assert_eq!(again.since("tom"), Some(NOW + 20));
        assert_eq!(again.with(&more, NOW + 50), again);
        // Another user id
        let other = people(&[("marie", 1000), ("lea", 1003)]);
        assert_eq!(again.with(&other, NOW + 60).since("lea"), Some(NOW + 60));
        // Not there in the version before only: the same account
        start_version(&host, "new", "old");
        let old = again.with(&there, NOW + 70);
        start_version(&host, "old", "new");
        assert_eq!(old.with(&more, NOW + 80).since("tom"), Some(NOW + 20));
        assert_eq!(Accounts::from_json(&again.to_json()), Some(again));
    }

    /// An account removed before its removal could be dated, then made again
    /// with the same user id: its home folder is newer than its absence
    #[test]
    fn an_account_made_again_is_another_one() {
        let host = Host::new("accounts-anew");
        start_version(&host, "", "new");
        let there = people(&[("tom", 1002)]);
        let noted = |missing: i64| {
            let text = format!(
                r#"{{"v":2,"accounts":{{"tom":{{"uid":1002,"version":"a","missing":{missing}}}}}}}"#
            );
            Accounts::from_json(&text).unwrap()
        };
        std::fs::create_dir_all(host.path("/home/tom")).unwrap();
        let now = made(&host.path("/home/tom")).unwrap();
        assert_eq!(
            noted(now - 60).with(&there, now).since("tom"),
            Some(now - 60)
        );
        // Not there in another version alone: the same folder
        assert_eq!(noted(now + 60).with(&there, now + 90).since("tom"), None);
        // An account that was there all along, on a clock set back
        let same = noted(now).with(&there, now);
        assert_eq!(same.with(&there, now - 600).since("tom"), None);
    }

    /// Renamed by an administrator, once or more, its home folder moved or
    /// not: the same account
    #[test]
    fn follows_an_account_renamed() {
        let host = Host::new("accounts-renamed");
        start_version(&host, "", "new");
        for user in ["paul", "lea"] {
            std::fs::create_dir_all(host.path(&format!("/home/{user}"))).unwrap();
        }
        let called = |name: &str, home: &str| {
            let mut people = people(&[("paul", 1000), (name, 1001)]);
            people[1].home = home.to_owned();
            people
        };
        let lea = called("lea", "/home/lea");
        let alex = called("alex", "/home/lea");
        let first = Accounts::default().with(&lea, NOW);
        // Not noted yet, then noted
        assert_eq!(first.renamed("lea", &alex), Some("alex"));
        let second = first.with(&alex, NOW + 10);
        assert_eq!(second.renamed("lea", &alex), Some("alex"));
        assert_eq!(second.renamed("tom", &alex), None);
        // Again, with its folder
        std::fs::rename(host.path("/home/lea"), host.path("/home/marie")).unwrap();
        let marie = called("marie", "/home/marie");
        let third = second.with(&marie, NOW + 20);
        assert_eq!(third.renamed("lea", &marie), Some("marie"));
        assert_eq!(third.renamed("alex", &marie), Some("marie"));
        assert_eq!(Accounts::from_json(&third.to_json()), Some(third.clone()));
        // Its first name back
        let back = called("lea", "/home/marie");
        let fourth = third.with(&back, NOW + 30);
        assert_eq!(fourth.renamed("marie", &back), Some("lea"));
        // The version before still has the name in between
        start_version(&host, "new", "old");
        let old = called("alex", "/home/marie");
        assert_eq!(
            fourth.with(&old, NOW + 40).renamed("lea", &old),
            Some("alex")
        );
        // A former name given to another account is that account's
        start_version(&host, "old", "new");
        let mut more = called("marie", "/home/marie");
        more.extend(people(&[("alex", 1002)]));
        let given = third.with(&more, NOW + 50);
        let left = given.with(&marie, NOW + 60);
        assert_eq!(left.renamed("alex", &marie), None);
        assert_eq!(left.renamed("lea", &marie), Some("marie"));
        // Removed, and its user id given to an account of its own
        std::fs::create_dir_all(host.path("/home/tom")).unwrap();
        let tom = called("tom", "/home/tom");
        assert_eq!(first.renamed("lea", &tom), None);
        assert_eq!(first.with(&tom, NOW + 70).renamed("lea", &tom), None);
    }

    /// usermod gives the new name first, and moves the home folder after:
    /// noted in between, the account is the same once its folder is there
    #[test]
    fn follows_an_account_whose_folder_moves_later() {
        let host = Host::new("accounts-moves-later");
        start_version(&host, "", "new");
        for user in ["lea", "marie"] {
            std::fs::create_dir_all(host.path(&format!("/home/{user}"))).unwrap();
        }
        let at = |name: &str| people(&[(name, 1001), ("marie", 1000)]);
        let first = Accounts::default().with(&at("lea"), NOW);
        let (zoe, nora) = (at("zoe"), at("nora"));
        let between = first.with(&zoe, NOW + 1);
        assert_eq!(between.renamed("lea", &zoe), None);
        let read = Accounts::from_json(&between.to_json());
        assert_eq!(read, Some(between.clone()));
        // Noted again meanwhile, or renamed once more
        assert_eq!(between.with(&zoe, NOW + 2), between);
        let again = between.with(&nora, NOW + 2);
        // Another folder: another account, given the same user id
        std::fs::create_dir_all(host.path("/home/zoe")).unwrap();
        assert_eq!(between.renamed("lea", &zoe), None);
        let other = between.with(&zoe, NOW + 3);
        std::fs::remove_dir(host.path("/home/zoe")).unwrap();
        // Its own
        std::fs::rename(host.path("/home/lea"), host.path("/home/zoe")).unwrap();
        assert_eq!(other.renamed("lea", &zoe), None);
        assert_eq!(between.renamed("lea", &zoe), Some("zoe"));
        let after = between.with(&zoe, NOW + 3);
        assert_eq!(after.renamed("lea", &zoe), Some("zoe"));
        // (sure from then on, wherever its folder goes)
        std::fs::rename(host.path("/home/zoe"), host.path("/home/nora")).unwrap();
        assert_eq!(after.renamed("lea", &zoe), Some("zoe"));
        assert_eq!(again.renamed("lea", &nora), Some("nora"));
        assert_eq!(again.renamed("zoe", &nora), Some("nora"));
    }

    #[test]
    fn a_name_waited_for_given_to_another_account() {
        let host = Host::new("accounts-awaited-given");
        start_version(&host, "", "new");
        for user in ["lea", "max"] {
            std::fs::create_dir_all(host.path(&format!("/home/{user}"))).unwrap();
        }
        let zoe = people(&[("zoe", 1001)]);
        let mut more = people(&[("zoe", 1001), ("lea", 1003)]);
        more[1].home = "/home/max".to_owned();
        // (the other account has a new name too: nothing is noted of "lea")
        let seen = Accounts::default()
            .with(&people(&[("lea", 1001)]), NOW)
            .with(&zoe, NOW + 1)
            .with(&more, NOW + 2)
            .with(&people(&[("zoe", 1001), ("tom", 1003)]), NOW + 3);
        std::fs::rename(host.path("/home/lea"), host.path("/home/zoe")).unwrap();
        assert_eq!(seen.renamed("lea", &zoe), None);
    }

    /// The folder moved by hand, then the account renamed. And renamed
    /// twice, its folder moved late the second time
    #[test]
    fn follows_a_folder_moved_before_and_two_renames() {
        let host = Host::new("accounts-moved-before");
        start_version(&host, "", "new");
        std::fs::create_dir_all(host.path("/home/lea")).unwrap();
        let (lea, zoe) = (people(&[("lea", 1001)]), people(&[("zoe", 1001)]));
        let first = Accounts::default().with(&lea, NOW);
        std::fs::rename(host.path("/home/lea"), host.path("/home/zoe")).unwrap();
        let seen = first.with(&lea, NOW + 1).with(&zoe, NOW + 2);
        assert_eq!(seen.renamed("lea", &zoe), Some("zoe"));
        let nora = people(&[("nora", 1001)]);
        let seen = seen.with(&nora, NOW + 3);
        std::fs::rename(host.path("/home/zoe"), host.path("/home/nora")).unwrap();
        for seen in [seen.with(&nora, NOW + 4), seen] {
            assert_eq!(seen.renamed("lea", &nora), Some("nora"));
            assert_eq!(seen.renamed("zoe", &nora), Some("nora"));
        }
    }

    /// Its removal was noted: the next account with its user id does not
    /// wait for its folder
    #[test]
    fn a_removed_account_is_not_waited_for() {
        let host = Host::new("accounts-removed-not-awaited");
        start_version(&host, "", "new");
        std::fs::create_dir_all(host.path("/home/lea")).unwrap();
        let tom = people(&[("tom", 1001)]);
        let seen = Accounts::default()
            .with(&people(&[("lea", 1001)]), NOW)
            .with(&people(&[("marie", 1000)]), NOW + 1)
            .with(&tom, NOW + 2);
        assert_eq!(seen.0["tom"].awaited, None);
    }

    /// The user id of an account of one version is another person's in the
    /// other: not the same account, whatever became of their folders
    #[test]
    fn a_user_id_that_two_versions_gave() {
        let host = Host::new("accounts-two-versions");
        let make = |user: &str| {
            std::fs::create_dir_all(host.path(&format!("/home/{user}"))).unwrap();
        };
        let (lea, tom) = (people(&[("lea", 1001)]), people(&[("tom", 1001)]));
        let marie = people(&[("marie", 1000)]);
        let cases = [
            (true, true, true),
            (true, true, false),
            (true, false, true),
            (true, false, false),
            (false, true, true),
        ];
        for (removed_here, files_kept, noted_gone) in cases {
            let _ = std::fs::remove_dir_all(host.path("/home"));
            start_version(&host, "", "new");
            make("lea");
            let mut seen = Accounts::default().with(&lea, NOW);
            if !removed_here {
                start_version(&host, "new", "old");
            }
            // Léa is not there, and Tom is noted before his folder is made
            if noted_gone {
                seen = seen.with(&marie, NOW + 10);
            }
            seen = seen.with(&tom, NOW + 20);
            if !files_kept {
                std::fs::remove_dir(host.path("/home/lea")).unwrap();
            }
            make("tom");
            for noted in [false, true] {
                let mut seen = seen.clone();
                if noted {
                    seen = seen.with(&tom, NOW + 30);
                }
                let (here, there) = if removed_here {
                    ("new", "old")
                } else {
                    ("old", "new")
                };
                start_version(&host, here, there);
                assert_eq!(seen.renamed("tom", &lea), None);
                seen = seen.with(&lea, NOW + 90);
                assert_eq!(seen.renamed("tom", &lea), None);
                start_version(&host, there, here);
                assert_eq!(seen.renamed("lea", &tom), None);
                seen = seen.with(&tom, NOW + 180);
                assert_eq!(seen.renamed("lea", &tom), None);
            }
            let _ = std::fs::remove_dir_all(host.path("/etc"));
            for name in ["new", "old"] {
                let _ = std::fs::remove_dir_all(host.path(&format!("/etc-{name}")));
            }
        }
    }

    #[test]
    fn a_wrong_clock_does_not_shorten_the_wait() {
        for (since, now) in [
            (0, NOW),
            (NOW + 365 * 24 * 3600, NOW),
            (NOW, 0),
            (i64::MIN, i64::MAX),
        ] {
            let mut date = since;
            assert!(!waited(&mut date, now), "{since} {now}");
            assert_eq!(date, now);
        }
        let mut date = NOW;
        assert!(!waited(&mut date, NOW + WAIT) && waited(&mut date, NOW + WAIT + 1));
        assert_eq!(date, NOW);
    }

    #[test]
    fn a_newer_version_s_file_is_not_written_over() {
        let host = Host::new("accounts-newer");
        let text = r#"{"v":3,"accounts":{"lea":{"uid":1001,"version":"a"}},"more":1}"#;
        host.write(FILE, text);
        let before = Accounts::load();
        assert_eq!(before.uid("lea"), Some(1001));
        before
            .with(&people(&[("tom", 1002)]), NOW)
            .save(&before)
            .unwrap();
        assert_eq!(std::fs::read_to_string(path()).unwrap(), text);
    }

    #[test]
    fn damaged_files() {
        let host = Host::new("accounts-damaged");
        assert_eq!(Accounts::load(), Accounts::default());
        let accounts = Accounts::default().with(&people(&[("lea", 1001)]), NOW);
        accounts.save(&Accounts::default()).unwrap();
        for text in ["", "{", "[1]"] {
            host.write(FILE, text);
            assert_eq!(Accounts::load(), accounts, "{text}");
        }
        host.write(&format!("{FILE}.bak"), "{");
        assert_eq!(Accounts::load(), Accounts::default());
        for text in [
            "",
            "{",
            "[1]",
            "{\"accounts\": 5}",
            "{\"accounts\": {\"lea\": 1}}",
            "{\"accounts\": {\"lea\": {\"uid\": -1, \"version\": \"a\"}}}",
            "{\"accounts\": {\"lea\": {\"uid\": 1001}}}",
        ] {
            let read = Accounts::from_json(text).unwrap_or_default();
            assert_eq!(read, Accounts::default(), "{text}");
        }
    }
}
