// The family backup's files, shared by its service (backup.rs, as root)
// and the windows that show it (Control Center, the parental check-up):
// what a parent chose, where the copy stands, and how the copies are
// named on the disk.

use serde_json::{Value, json};
use std::path::PathBuf;

use crate::state_files;

/// The backup's folder: what was chosen and where the copy stands, that
/// everyone may read. The password, root's alone
pub const DIR: &str = "/var/lib/sterenn/backup";
pub const CONFIG: &str = "/var/lib/sterenn/backup/config.json";
pub const STATE: &str = "/var/lib/sterenn/backup/state.json";
pub const PASSWORD: &str = "/var/lib/sterenn/backup/password";
/// The id of the copies made at set-up (restic's), root's alone: a drive
/// with the same filesystem id but other copies, or none, gets no copy
pub const REPOSITORY: &str = "/var/lib/sterenn/backup/repository";
/// An empty file named after the chosen disk's filesystem id: what the
/// udev rule looks for when a disk is plugged in (90-sterenn-backup.rules)
pub const DISKS: &str = "/var/lib/sterenn/backup/disks";
/// Written when a copy ends: what each parent's session watches, to tell
/// at once when the drive is full (sterenn-backup-notice.path)
pub const ENDED: &str = "/var/lib/sterenn/backup/ended";
/// There while a copy runs: gone when it ends, and after a restart (a copy
/// cut short by a power cut is not under way)
pub const COPYING: &str = "/run/sterenn-backup/copying";
/// Under this much room on the drive, no copy starts: restic itself needs
/// some to write
pub const ROOM_FLOOR: u64 = 1_000_000_000;
/// The folder of the copies on the disk, next to what was there already
pub const FOLDER: &str = "Sterenn backup";
/// A copy opened in Files: one folder per person, gone at restart
pub const OPEN: &str = "/run/sterenn-backup/open";
/// The Family folder, and the name of its copies
pub const FAMILY_FOLDER: &str = "/var/home/Family";
pub const FAMILY: &str = "family-folder";
/// What an administrator asks for to see the copies of the drive that are
/// not this computer's own: another computer's, or of an account no longer
/// in the copy (no account can be named so)
pub const OTHERS: &str = ":others";

/// The drive is almost full: less room than a tenth of the family's files,
/// and never less than 5 GB (photos come in by the hundred)
pub fn almost_full(free: u64, size: u64) -> bool {
    free < (size / 10).max(5_000_000_000)
}

/// The name of an account's copies (restic's tag). `since`: when its name
/// was last free (Accounts::since), so that an account does not get the
/// copies of another one, removed, that had the same name
pub fn account_tag(user: &str, since: Option<i64>) -> String {
    match since {
        Some(since) => format!("account-{user}@{since}"),
        None => format!("account-{user}"),
    }
}

/// Whose copies a tag names: an account, or FAMILY
pub fn tag_owner(tag: &str) -> Option<String> {
    if tag == FAMILY {
        return Some(FAMILY.to_owned());
    }
    let account = tag.strip_prefix("account-")?;
    let user = match account.split_once('@') {
        Some((user, since)) => since.parse::<i64>().is_ok().then_some(user)?,
        None => account,
    };
    Some(user)
        .filter(|user| valid_user(user))
        .map(str::to_owned)
}

/// The computer's name in its copies' name (restic's host, "marie-pc_3f9a1c"):
/// what it was called when the backup was set up
pub fn computer_name(host: &str) -> &str {
    host.rsplit_once('_').map_or(host, |(name, _)| name)
}

/// A disk's filesystem id as udev names it (hex digits and dashes)
pub fn valid_disk(id: &str) -> bool {
    (4..=36).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// The chosen disk, while it is plugged in
pub fn disk_path(id: &str) -> PathBuf {
    crate::host::file("/dev/disk/by-uuid").join(id)
}

/// What a parent chose
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// The disk's filesystem id, its name as shown, its size in bytes
    pub disk: String,
    pub name: String,
    pub capacity: u64,
    /// The accounts left out: an account made later is in
    pub left_out: Vec<String>,
    pub family: bool,
    /// With a password: the disk cannot be read without it
    pub protected: bool,
    /// This computer in the copies (restic's host): its name and a few
    /// letters of its own, fixed at set-up, so that renaming it changes
    /// nothing and two computers can share a drive
    pub computer: String,
}

impl Config {
    pub fn load() -> Option<Config> {
        Config::parse(&std::fs::read_to_string(crate::host::file(CONFIG)).ok()?)
    }

    /// Set up once, its settings now unreadable: their file damaged, or
    /// gone while the drive's marker stays. Set up again on the same
    /// drive, the copies on it go on.
    pub fn lost() -> bool {
        Config::load().is_none()
            && (crate::host::file(CONFIG).exists()
                || std::fs::read_dir(crate::host::file(DISKS))
                    .is_ok_and(|mut disks| disks.next().is_some()))
    }

    pub fn parse(text: &str) -> Option<Config> {
        let value: Value = serde_json::from_str(text).ok()?;
        let disk = value["disk"].as_str().filter(|id| valid_disk(id))?;
        Some(Config {
            disk: disk.to_owned(),
            name: value["name"].as_str().unwrap_or_default().to_owned(),
            capacity: value["capacity"].as_u64().unwrap_or_default(),
            left_out: value["left_out"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|user| user.as_str().map(str::to_owned))
                .collect(),
            family: value["family"].as_bool().unwrap_or(true),
            protected: value["protected"].as_bool().unwrap_or(true),
            computer: value["computer"]
                .as_str()
                .filter(|host| valid_host(host))
                .unwrap_or_default()
                .to_owned(),
        })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "disk": self.disk,
            "name": self.name,
            "capacity": self.capacity,
            "left_out": self.left_out,
            "family": self.family,
            "protected": self.protected,
            "computer": self.computer,
        })
    }

    /// Written for everyone to read, with what a newer version of the system
    /// added to it
    pub fn save(&self) -> std::io::Result<()> {
        let path = crate::host::file(CONFIG);
        let text = state_files::with_unknown_keys(&path, self.to_json()).to_string();
        state_files::write_whole(&path, &text)
    }

    pub fn includes(&self, user: &str) -> bool {
        !self.left_out.iter().any(|out| out == user)
    }
}

/// Takes the accounts that are gone out of those left out: one made later
/// under the same name is in the copy, as any new one
pub fn forget_left_out(gone: impl Fn(&str) -> bool) -> std::io::Result<()> {
    let Some(mut config) = Config::load() else {
        return Ok(());
    };
    let before = config.left_out.len();
    config.left_out.retain(|user| !gone(user));
    if config.left_out.len() == before {
        return Ok(());
    }
    config.save()
}

/// Why the last copy did not end
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Problem {
    /// The disk has no room left
    Full,
    /// The disk went away in the middle
    Gone,
    /// Someone pressed Stop
    Stopped,
    /// The computer went off in the middle
    Cut,
    Failed,
    /// The drive holds no copies of this backup: their folder is gone, or
    /// they are other copies (a new backup starts only when a parent asks)
    Other,
}

impl Problem {
    fn name(self) -> &'static str {
        match self {
            Problem::Full => "full",
            Problem::Gone => "gone",
            Problem::Stopped => "stopped",
            Problem::Cut => "cut",
            Problem::Failed => "failed",
            Problem::Other => "other",
        }
    }

    fn named(name: &str) -> Option<Problem> {
        [
            Problem::Full,
            Problem::Gone,
            Problem::Stopped,
            Problem::Cut,
            Problem::Failed,
            Problem::Other,
        ]
        .into_iter()
        .find(|problem| problem.name() == name)
    }
}

/// Where the copy stands
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub copying: bool,
    /// The copy made, a part of the copies is being read again
    pub checking: bool,
    /// Whose files are copied now (FAMILY: the Family folder), the
    /// how-manieth of how many
    pub who: String,
    pub index: u32,
    pub count: u32,
    /// Bytes looked at and to look at, for the whole copy, and the
    /// seconds left as restic guesses them
    pub done: u64,
    pub total: u64,
    pub left: Option<u64>,
    /// When the last whole copy ended (seconds since 1970)
    pub last: Option<u64>,
    /// When the last try ended, whole or not
    pub tried: Option<u64>,
    /// When a part of the copies was last read again, and which twelfth
    pub checked: Option<u64>,
    pub check_part: u32,
    /// When reading them again found damage, until a new backup starts
    pub damaged: Option<u64>,
    /// How big the family's files were then
    pub size: u64,
    /// The room left on the drive after the last copy, whole or not
    pub free: Option<u64>,
    /// Why the last copy did not end, until one ends
    pub problem: Option<Problem>,
    /// The files that this computer's disk could not read, in the last
    /// whole copy: they are not in it
    pub unread: u32,
}

impl State {
    /// Where the copy stands (nothing copied yet when unreadable)
    pub fn load() -> State {
        std::fs::read_to_string(crate::host::file(STATE))
            .ok()
            .and_then(|text| State::parse(&text))
            .unwrap_or_default()
            .settled(crate::host::file(COPYING).exists())
    }

    /// A copy said to be under way when none runs is one that the computer
    /// cut short, going off in the middle
    pub fn settled(mut self, running: bool) -> State {
        if self.copying && !running {
            self.copying = false;
            self.checking = false;
            self.left = None;
            self.problem = Some(Problem::Cut);
        }
        self
    }

    pub fn parse(text: &str) -> Option<State> {
        let value: Value = serde_json::from_str(text).ok()?;
        let number = |key: &str| value[key].as_u64().unwrap_or_default();
        Some(State {
            copying: value["copying"].as_bool().unwrap_or_default(),
            checking: value["checking"].as_bool().unwrap_or_default(),
            who: value["who"].as_str().unwrap_or_default().to_owned(),
            index: u32::try_from(number("index")).unwrap_or_default(),
            count: u32::try_from(number("count")).unwrap_or_default(),
            done: number("done"),
            total: number("total"),
            left: value["left"].as_u64(),
            last: value["last"].as_u64(),
            tried: value["tried"].as_u64(),
            checked: value["checked"].as_u64(),
            check_part: u32::try_from(number("check_part")).unwrap_or_default(),
            damaged: value["damaged"].as_u64(),
            size: number("size"),
            free: value["free"].as_u64(),
            problem: value["problem"].as_str().and_then(Problem::named),
            unread: u32::try_from(number("unread")).unwrap_or(u32::MAX),
        })
    }

    pub fn to_json(&self) -> String {
        json!({
            "copying": self.copying,
            "checking": self.checking,
            "who": self.who,
            "index": self.index,
            "count": self.count,
            "done": self.done,
            "total": self.total,
            "left": self.left,
            "last": self.last,
            "tried": self.tried,
            "checked": self.checked,
            "check_part": self.check_part,
            "damaged": self.damaged,
            "size": self.size,
            "free": self.free,
            "problem": self.problem.map(Problem::name),
            "unread": self.unread,
        })
        .to_string()
    }
}

/// The accounts of people (not the system's) in passwd's lines: regular
/// ids, a home under /home, a shell to log in with. With their uid and home
pub fn people(passwd: &str) -> Vec<(String, u32, PathBuf)> {
    passwd
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split(':').collect();
            let [user, _, uid, _, _, home, shell] = fields[..] else {
                return None;
            };
            let uid: u32 = uid.parse().ok()?;
            ((1000..60000).contains(&uid)
                && (home.starts_with("/home/") || home.starts_with("/var/home/"))
                && !shell.ends_with("/nologin")
                && !shell.ends_with("/false"))
            .then(|| (user.to_owned(), uid, PathBuf::from(home)))
        })
        .collect()
}

/// A computer's name in its copies, as set-up makes it (letters, digits,
/// "-", "_" and ".")
pub fn valid_host(host: &str) -> bool {
    (1..=80).contains(&host.len())
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A user name as useradd makes them: nothing that could be read as an
/// option or a path
pub fn valid_user(user: &str) -> bool {
    !user.is_empty()
        && user.len() <= 32
        && !user.starts_with('-')
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && user != "."
        && user != ".."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_choice_is_read_back() {
        let config = Config {
            disk: "1b2c-3D4E".to_owned(),
            name: "SanDisk Extreme".to_owned(),
            capacity: 1_000_000_000_000,
            left_out: vec!["tom".to_owned()],
            family: true,
            protected: false,
            computer: "marie-pc_3f9a1c".to_owned(),
        };
        assert_eq!(
            Config::parse(&config.to_json().to_string()),
            Some(config.clone())
        );
        assert!(config.includes("lea") && !config.includes("tom"));
        // (a disk id that is not one: nothing chosen)
        assert_eq!(Config::parse(r#"{"disk": "../sda"}"#), None);
    }

    /// Never set up: nothing lost. Set up, then its file damaged, or gone
    /// with the drive's marker left: to set up again
    #[test]
    fn settings_that_cannot_be_read_are_lost() {
        let host = crate::host::Host::new("backup-settings-lost");
        assert!(!Config::lost());
        host.write(&format!("{DISKS}/1b2c-3d4e"), "");
        assert!(Config::lost());
        host.write(CONFIG, r#"{"disk": "1b2c-3d4e"}"#);
        assert!(!Config::lost());
        host.write(CONFIG, "{\"disk\": \"1b2c");
        assert!(Config::lost());
        std::fs::remove_dir_all(crate::host::file(DISKS)).unwrap();
        assert!(Config::lost());
    }

    /// Someone left out, removed since: the next account of that name is in
    #[test]
    fn a_removed_account_is_no_longer_left_out() {
        let host = crate::host::Host::new("backup-left-out");
        forget_left_out(|_| true).unwrap();
        assert!(!host.exists(CONFIG));
        let text = r#"{"disk":"1b2c-3d4e","left_out":["paul","tom"],"newer":[1]}"#;
        host.write(CONFIG, text);
        forget_left_out(|_| false).unwrap();
        assert_eq!(
            std::fs::read_to_string(host.path(CONFIG)).unwrap(),
            text,
            "nobody gone: not written again"
        );
        forget_left_out(|user| user == "tom").unwrap();
        let config = Config::load().unwrap();
        assert!(config.includes("tom") && !config.includes("paul"));
        // (what a newer version added stays, and everyone may read it)
        let text = std::fs::read_to_string(host.path(CONFIG)).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["newer"], json!([1]));
    }

    #[test]
    fn where_the_copy_stands_is_read_back() {
        let state = State {
            copying: true,
            who: "lea".to_owned(),
            index: 3,
            count: 5,
            done: 98,
            total: 212,
            left: Some(1500),
            last: Some(1_765_000_000),
            tried: Some(1_765_000_100),
            checked: Some(1_764_000_000),
            check_part: 4,
            damaged: None,
            checking: false,
            size: 212,
            free: Some(40),
            problem: Some(Problem::Gone),
            unread: 3,
        };
        assert_eq!(State::parse(&state.to_json()), Some(state));
        assert_eq!(State::parse("{}"), Some(State::default()));
    }

    #[test]
    fn a_copy_cut_short_by_a_power_cut_is_not_under_way() {
        let state = State {
            copying: true,
            left: Some(300),
            ..State::default()
        };
        assert_eq!(state.clone().settled(true), state);
        let after = state.settled(false);
        assert!(!after.copying && after.left.is_none());
        assert_eq!(after.problem, Some(Problem::Cut));
    }

    #[test]
    fn copies_say_whose_and_from_which_computer() {
        assert_eq!(tag_owner("account-lea").as_deref(), Some("lea"));
        assert_eq!(tag_owner(FAMILY).as_deref(), Some(FAMILY));
        for tag in [
            "account-../x",
            "account-lea@",
            "account-lea@x",
            "account-@5",
            "lea",
        ] {
            assert_eq!(tag_owner(tag), None, "{tag}");
        }
        for since in [None, Some(1_797_523_200)] {
            assert_eq!(
                tag_owner(&account_tag("lea", since)).as_deref(),
                Some("lea")
            );
        }
        assert_eq!(computer_name("marie-pc_3f9a1c"), "marie-pc");
        assert_eq!(computer_name("pc"), "pc");
        assert!(valid_host("marie-pc_3f9a1c") && !valid_host("-x") && !valid_host("a b"));
        assert!(!valid_user(OTHERS));
    }

    #[test]
    fn a_drive_is_almost_full_before_it_is_full() {
        const GB: u64 = 1_000_000_000;
        // 212 GB of files: almost full under 21 GB left
        assert!(!almost_full(30 * GB, 212 * GB));
        assert!(almost_full(20 * GB, 212 * GB));
        // Few files: 5 GB left at least
        assert!(almost_full(4 * GB, 12 * GB) && !almost_full(6 * GB, 12 * GB));
    }

    #[test]
    fn only_people_are_backed_up() {
        let passwd = "root:x:0:0:root:/root:/bin/bash\n\
            marie:x:1000:1000:Marie:/var/home/marie:/bin/bash\n\
            nobody:x:65534:65534:Kernel Overflow User:/:/usr/sbin/nologin\n\
            lea:x:1001:1001:Léa:/var/home/lea:/bin/bash\n\
            gone:x:1002:1002::/var/home/gone:/usr/sbin/nologin\n";
        let users: Vec<String> = people(passwd).into_iter().map(|(user, ..)| user).collect();
        assert_eq!(users, ["marie", "lea"]);
    }

    #[test]
    fn names_that_are_not_accounts_are_refused() {
        assert!(valid_user("lea") && valid_user("lea-martin2"));
        assert!(!valid_user("-x") && !valid_user("../etc") && !valid_user(""));
        assert!(valid_disk("1b2c-3D4E") && valid_disk("0f1e2d3c-4b5a-6978-8a9b-0c1d2e3f4a5b"));
        assert!(!valid_disk("../../sda") && !valid_disk("ab"));
    }
}
