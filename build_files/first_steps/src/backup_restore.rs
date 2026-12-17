// The family backup: getting files back. The dates of someone's copies
// made on this computer, then one of them opened read-only (restic mount,
// as root) in a folder only the person who asked can reach, for Files. It
// closes with "Close the copy", at logout and when the drive is pulled out.
// An administrator also reaches the drive's other copies: another
// computer's, or of an account no longer in the copy (OTHERS).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use sterenn_core::backup_files::{self, Config, FAMILY, OPEN, OTHERS};

use crate::backup_disk::{mount, unmount};
use crate::{NOT_PLUGGED, NOT_YOURS, restic};

/// Where the drive is mounted while copies are listed or open
const DISK: &str = "/run/sterenn-backup/disk";

/// The name of someone's copies
fn tag(who: &str) -> String {
    if who == FAMILY {
        FAMILY.to_owned()
    } else {
        backup_files::account_tag(who)
    }
}

/// The service that keeps a person's copy open
fn unit(uid: u32) -> String {
    format!("sterenn-backup-open-{uid}.service")
}

/// A unit name as systemd-run reads it in a --property list, where a
/// backslash escapes the next character (dev-disk-by\x2duuid-...)
fn unit_word(name: &str) -> String {
    name.replace('\\', "\\\\")
}

/// A copy as restic lists it
struct Snapshot {
    time: u64,
    id: String,
    host: String,
    path: String,
    tags: Vec<String>,
}

impl Snapshot {
    /// Its name (an account's, or the Family folder's)
    fn tag(&self) -> &str {
        self.tags.first().map_or("", String::as_str)
    }

    /// Whether it is one of the copies this computer makes now: not
    /// another computer's, nor of someone no longer in the copy
    fn own(&self, config: &Config, people: &[String]) -> bool {
        self.host == config.computer
            && match backup_files::tag_owner(self.tag()) {
                Some(who) if who == FAMILY => config.family,
                Some(user) => config.includes(&user) && people.contains(&user),
                None => false,
            }
    }
}

/// The accounts of this computer
fn people() -> Vec<String> {
    crate::people().into_iter().map(|(user, ..)| user).collect()
}

/// restic's list of copies (snapshots --json)
fn snapshots(json: &[u8]) -> Vec<Snapshot> {
    let Ok(serde_json::Value::Array(list)) = serde_json::from_slice(json) else {
        return Vec::new();
    };
    let mut snapshots: Vec<Snapshot> = list
        .iter()
        .filter_map(|snapshot| {
            Some(Snapshot {
                time: unix_time(snapshot["time"].as_str()?)?,
                id: snapshot["short_id"].as_str()?.to_owned(),
                host: snapshot["hostname"].as_str().unwrap_or_default().to_owned(),
                path: snapshot["paths"][0].as_str()?.to_owned(),
                tags: snapshot["tags"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|tag| tag.as_str().map(str::to_owned))
                    .collect(),
            })
        })
        .collect();
    snapshots.sort_by_key(|snapshot| std::cmp::Reverse(snapshot.time));
    snapshots
}

/// Seconds since 1970 of a time as restic writes it
/// (2026-12-06T17:40:12.5+01:00)
fn unix_time(text: &str) -> Option<u64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    // (days from 1970-01-01, Howard Hinnant's civil calendar)
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let of_cycle = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    let days = era * 146_097 + of_cycle - 719_468;
    let zone = text
        .get(19..)?
        .trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first() {
        Some(b'Z') | None => 0,
        Some(sign) => {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6)?.parse().ok()?;
            let offset = hours * 3600 + minutes * 60;
            if *sign == b'-' { -offset } else { offset }
        }
    };
    u64::try_from(days * 86_400 + hour * 3600 + minute * 60 + second - offset).ok()
}

/// The drive mounted for the copies, or why not
fn disk(config: &Config) -> Result<PathBuf, u8> {
    let device = backup_files::disk_path(&config.disk);
    if !device.exists() {
        return Err(NOT_PLUGGED);
    }
    mount(&device, Path::new(DISK)).ok_or(1)
}

/// The drive let go once no copy is open
fn release() {
    let open = Command::new("systemctl")
        .args([
            "list-units",
            "--quiet",
            "--plain",
            "--no-legend",
            "--state=active",
        ])
        .arg("sterenn-backup-open-*")
        .output()
        .is_ok_and(|output| !output.stdout.is_empty());
    if !open {
        unmount(Path::new(DISK));
    }
}

/// The dates of someone's copies made here, newest first: "<seconds since
/// 1970> <id>" on a line; for OTHERS, the drive's other copies, each line
/// followed by the copy's computer and name
pub(crate) fn dates(who: &str) -> u8 {
    let Some(config) = Config::load() else {
        return 1;
    };
    let at = match disk(&config) {
        Ok(at) => at,
        Err(code) => return code,
    };
    let mut command = restic(&at, &config);
    command.args(["snapshots", "--json", "--no-lock"]);
    if who != OTHERS {
        command
            .args(["--host", &config.computer])
            .args(["--tag", &tag(who)]);
    }
    let output = command.output();
    release();
    let Ok(output) = output.map_err(|error| eprintln!("restic: {error}")) else {
        return 1;
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        return 1;
    }
    if who != OTHERS {
        for snapshot in snapshots(&output.stdout) {
            println!("{} {}", snapshot.time, snapshot.id);
        }
        return 0;
    }
    let people = people();
    for snapshot in snapshots(&output.stdout) {
        if !snapshot.own(&config, &people) && backup_files::tag_owner(snapshot.tag()).is_some() {
            let (time, id, host) = (snapshot.time, &snapshot.id, &snapshot.host);
            println!("{time} {id} {host} {}", snapshot.tag());
        }
    }
    0
}

/// One of someone's copies, opened for the caller: prints the folder to
/// show in Files
pub(crate) fn open(who: &str, id: &str) -> u8 {
    let Some(config) = Config::load() else {
        return 1;
    };
    let uid = crate::caller().1;
    let at = match disk(&config) {
        Ok(at) => at,
        Err(code) => return code,
    };
    let listed = restic(&at, &config)
        .args(["snapshots", "--json", "--no-lock", id])
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| snapshots(&output.stdout))
        .unwrap_or_default();
    // (an id of someone else's copies is refused)
    let people = people();
    let Some(snapshot) = listed.into_iter().find(|snapshot| {
        if who == OTHERS {
            !snapshot.own(&config, &people)
        } else {
            snapshot.host == config.computer && snapshot.tags.contains(&tag(who))
        }
    }) else {
        release();
        return NOT_YOURS;
    };
    let Some(whose) = backup_files::tag_owner(snapshot.tag()) else {
        release();
        return NOT_YOURS;
    };
    stop(uid);
    let Some(shown) = mount_copy(&at, &config, uid, &snapshot) else {
        stop(uid);
        return 1;
    };
    let about = Path::new(OPEN).join(uid.to_string()).join("about");
    let _ = std::fs::write(about, format!("{whose}\n{}\n", snapshot.time));
    println!("{}", shown.display());
    0
}

/// The copies mounted by a service of their own (restic mount runs until
/// stopped), bound to the person's session and to the drive; the folder of
/// the copy chosen, once there
fn mount_copy(at: &Path, config: &Config, uid: u32, snapshot: &Snapshot) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let own = Path::new(OPEN).join(uid.to_string());
    let point = own.join("copy");
    std::fs::create_dir_all(&point).ok()?;
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700)).ok()?;
    std::os::unix::fs::chown(&own, Some(uid), None).ok()?;
    let device = Command::new("systemd-escape")
        .args(["--path", "--suffix=device"])
        .arg(backup_files::disk_path(&config.disk))
        .output()
        .ok()?;
    let device = unit_word(String::from_utf8_lossy(&device.stdout).trim());
    let mut restic = restic(at, config);
    restic.args([
        "mount",
        "--host",
        &snapshot.host,
        "--tag",
        snapshot.tag(),
        "--allow-other",
        "--no-default-permissions",
    ]);
    restic.args(["--path-template", "ids/%i"]).arg(&point);
    let mut run = Command::new("systemd-run");
    run.arg("--quiet")
        .arg(format!("--unit={}", unit(uid)))
        .arg("--description=A copy of the family backup, open in Files")
        .arg(format!("--property=BindsTo=user@{uid}.service {device}"))
        .arg(format!("--property=After=user@{uid}.service {device}"))
        .arg(format!(
            "--property=ExecStopPost=/usr/libexec/sterenn-backup closed {uid}"
        ));
    // (no namespace of its own: Files must see the mount)
    for property in [
        "NoNewPrivileges=yes",
        "IPAddressDeny=any",
        "RestrictAddressFamilies=AF_UNIX",
        "RestrictRealtime=yes",
        "LockPersonality=yes",
    ] {
        run.arg(format!("--property={property}"));
    }
    for (key, value) in restic.get_envs() {
        if let Some(value) = value {
            let mut pair = key.to_os_string();
            pair.push("=");
            pair.push(value);
            run.arg("--setenv").arg(pair);
        }
    }
    run.arg("--")
        .arg(restic.get_program())
        .args(restic.get_args());
    let started = run
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !started {
        return None;
    }
    let shown = point
        .join("ids")
        .join(&snapshot.id)
        .join(snapshot.path.trim_start_matches('/'));
    for _ in 0..120 {
        if shown.is_dir() {
            return Some(shown);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("The copy did not open in a minute");
    None
}

/// The caller's open copy closed
pub(crate) fn close(uid: u32) -> u8 {
    stop(uid);
    0
}

/// The service of a person's copy stopped (often none is running)
fn stop(uid: u32) {
    let _ = Command::new("systemctl")
        .args(["stop", &unit(uid)])
        .stderr(Stdio::null())
        .status();
}

/// After a copy was closed (its service's ExecStopPost): its folder
/// emptied, the drive let go if no other copy is open
pub(crate) fn closed(uid: u32) -> u8 {
    let own = Path::new(OPEN).join(uid.to_string());
    unmount(&own.join("copy"));
    let _ = std::fs::remove_file(own.join("about"));
    release();
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_names_keep_their_backslashes() {
        assert_eq!(
            unit_word(r"dev-disk-by\x2duuid-1B2C\x2d3D4E.device"),
            r"dev-disk-by\\x2duuid-1B2C\\x2d3D4E.device"
        );
    }

    #[test]
    fn restic_times_are_read() {
        assert_eq!(unix_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            unix_time("2026-12-06T17:40:12.123456789+01:00"),
            Some(1_796_575_212)
        );
        assert_eq!(unix_time("2026-12-06T16:40:12Z"), Some(1_796_575_212));
        assert_eq!(unix_time("2026-12-06T11:40:12-05:00"), Some(1_796_575_212));
        assert_eq!(unix_time("yesterday"), None);
    }

    #[test]
    fn copies_are_listed_newest_first() {
        let json = br#"[
            {"time":"2026-12-05T18:15:00+01:00","short_id":"aaaa1111","hostname":"marie-pc_3f9a1c","paths":["/var/home/lea"],"tags":["account-lea"]},
            {"time":"2026-12-07T18:02:00+01:00","short_id":"bbbb2222","hostname":"marie-pc_3f9a1c","paths":["/var/home/lea"],"tags":["account-lea"]}
        ]"#;
        let listed = snapshots(json);
        assert_eq!(listed[0].id, "bbbb2222");
        assert_eq!(listed[1].path, "/var/home/lea");
        assert_eq!(listed[1].host, "marie-pc_3f9a1c");
        assert!(listed[1].tags.contains(&tag("lea")));
        assert_eq!(tag(FAMILY), "family-folder");
    }

    #[test]
    fn the_other_copies_are_another_computers_or_of_someone_gone() {
        let config = Config {
            disk: "1b2c-3d4e".to_owned(),
            name: "SanDisk".to_owned(),
            capacity: 0,
            left_out: vec!["tom".to_owned()],
            family: true,
            protected: true,
            computer: "marie-pc_3f9a1c".to_owned(),
        };
        let people = ["lea".to_owned(), "tom".to_owned()];
        let copy = |host: &str, tag: &str| Snapshot {
            time: 0,
            id: "aaaa1111".to_owned(),
            host: host.to_owned(),
            path: String::new(),
            tags: vec![tag.to_owned()],
        };
        assert!(copy("marie-pc_3f9a1c", "account-lea").own(&config, &people));
        assert!(copy("marie-pc_3f9a1c", FAMILY).own(&config, &people));
        // Left out, an account removed, another computer
        assert!(!copy("marie-pc_3f9a1c", "account-tom").own(&config, &people));
        assert!(!copy("marie-pc_3f9a1c", "account-paul").own(&config, &people));
        assert!(!copy("old-pc_77aa01", "account-lea").own(&config, &people));
        assert!(!copy("old-pc_77aa01", FAMILY).own(&config, &people));
    }
}
