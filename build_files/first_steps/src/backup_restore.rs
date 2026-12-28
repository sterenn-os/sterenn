// The family backup: getting files back. The dates of someone's copies
// made on this computer, then one of them opened read-only (restic mount,
// as root) in a folder only the person who asked can reach, for Files. It
// closes with "Close the copy", at logout and when the drive is pulled out.
// An administrator also reaches the drive's other copies: another
// computer's, or of an account no longer in the copy (OTHERS).

use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use sterenn_core::accounts_seen::Accounts;
use sterenn_core::backup_files::{self, Config, FAMILY, OPEN, OTHERS};
use sterenn_core::{acl, calendar};

use crate::backup_disk::{mount, unmount};
use crate::{NOT_PLUGGED, NOT_YOURS, alone, host, restic};

/// Where the drive is mounted while copies are listed or open
const DISK: &str = "/run/sterenn-backup/disk";
/// Held by the program that uses the drive there: another must not let it go
const TURN: &str = "/run/sterenn-backup/disk.lock";
/// How long one waits for its turn. A copy has a minute to open.
const TURN_WITHIN: Duration = Duration::from_secs(90);

/// The name of someone's copies
pub(crate) fn tag(who: &str, accounts: &Accounts) -> String {
    if who == FAMILY {
        FAMILY.to_owned()
    } else {
        backup_files::account_tag(who, accounts.since(who))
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

    /// Whether it is one of the copies this computer makes now (`ours`):
    /// not another computer's, nor of someone no longer in the copy
    fn own(&self, config: &Config, ours: &[String]) -> bool {
        self.host == config.computer && ours.iter().any(|tag| tag == self.tag())
    }
}

/// The names of the copies this computer makes now
fn ours(config: &Config, accounts: &Accounts) -> Vec<String> {
    crate::people()
        .into_iter()
        .map(|(user, ..)| user)
        .filter(|user| config.includes(user))
        .chain(config.family.then(|| FAMILY.to_owned()))
        .map(|who| tag(&who, accounts))
        .collect()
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
    let days = calendar::day_number_of(year, month, day)?;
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

/// The turn of this program on the drive. As it ends, the drive is let go if
/// no copy is open.
struct Turn {
    _lock: File,
}

impl Turn {
    fn within(limit: Duration) -> Option<Self> {
        alone::hold(&host::file(TURN), limit).map(|_lock| Turn { _lock })
    }

    fn wait() -> Result<Self, u8> {
        Turn::within(TURN_WITHIN).ok_or_else(|| {
            eprintln!("The backup's drive is still used by another program");
            1
        })
    }
}

/// The drive mounted for the copies, or why not
fn disk(config: &Config) -> Result<PathBuf, u8> {
    let device = crate::device(&config.disk);
    if !device.exists() {
        return Err(NOT_PLUGGED);
    }
    mount(&device, &host::file(DISK)).ok_or(1)
}

impl Drop for Turn {
    fn drop(&mut self) {
        let open = host::program("systemctl")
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
            unmount(&host::file(DISK));
        }
    }
}

/// The dates of someone's copies made here, newest first: "<seconds since
/// 1970> <id>" on a line. For OTHERS, the drive's other copies, each line
/// followed by the copy's computer and name
pub(crate) fn dates(who: &str) -> u8 {
    match date_lines(who) {
        Ok(lines) => {
            print!("{lines}");
            0
        }
        Err(code) => code,
    }
}

fn date_lines(who: &str) -> Result<String, u8> {
    let config = crate::config().ok_or(1)?;
    let turn = Turn::wait()?;
    let at = disk(&config)?;
    let mut command = restic(&at, &config);
    command.args(["snapshots", "--json", "--no-lock"]);
    if who != OTHERS {
        command
            .args(["--host", &config.computer])
            .args(["--tag", &tag(who, &Accounts::load())]);
    }
    let output = command.output();
    drop(turn);
    let Ok(output) = output.map_err(|error| eprintln!("restic: {error}")) else {
        return Err(1);
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        return Err(1);
    }
    let listed = snapshots(&output.stdout);
    if who != OTHERS {
        return Ok(listed
            .iter()
            .map(|snapshot| format!("{} {}\n", snapshot.time, snapshot.id))
            .collect());
    }
    let ours = ours(&config, &Accounts::load());
    Ok(listed
        .iter()
        .filter(|snapshot| {
            !snapshot.own(&config, &ours) && backup_files::tag_owner(snapshot.tag()).is_some()
        })
        .map(|snapshot| {
            let (time, id, host) = (snapshot.time, &snapshot.id, &snapshot.host);
            format!("{time} {id} {host} {}\n", snapshot.tag())
        })
        .collect())
}

/// One of someone's copies, opened for the caller: prints the folder to
/// show in Files. It takes the place of the one they had open, or that was
/// still opening.
pub(crate) fn open(who: &str, id: &str) -> u8 {
    let Some(config) = crate::config() else {
        return 1;
    };
    let uid = crate::caller().1;
    // (its program then ends its turn)
    stop(uid);
    let turn = match Turn::wait() {
        Ok(turn) => turn,
        Err(code) => return code,
    };
    // (started just after: closed before the drive is used, which goes with
    // the last open copy)
    stop(uid);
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
    let accounts = Accounts::load();
    let Some(snapshot) = listed.into_iter().find(|snapshot| {
        if who == OTHERS {
            !snapshot.own(&config, &ours(&config, &accounts))
        } else {
            snapshot.host == config.computer && snapshot.tag() == tag(who, &accounts)
        }
    }) else {
        return NOT_YOURS;
    };
    let Some(whose) = backup_files::tag_owner(snapshot.tag()) else {
        return NOT_YOURS;
    };
    let Some(shown) = mount_copy(&at, &config, uid, &snapshot) else {
        stop(uid);
        return 1;
    };
    let about = host::file(OPEN).join(uid.to_string()).join("about");
    let _ = std::fs::write(about, format!("{whose}\n{}\n", snapshot.time));
    drop(turn);
    println!("{}", shown.display());
    0
}

/// The copies mounted by a service of their own (restic mount runs until
/// stopped), bound to the person's session and to the drive. The folder of
/// the copy chosen, once there
fn mount_copy(at: &Path, config: &Config, uid: u32, snapshot: &Snapshot) -> Option<PathBuf> {
    let point = folder(uid)
        .inspect_err(|error| eprintln!("The copy's folder: {error}"))
        .ok()?;
    let device = host::program("systemd-escape")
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
    let mut run = host::program("systemd-run");
    // (one that ended badly leaves its name to the next one)
    run.args(["--quiet", "--collect"])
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
        if crate::systemctl(&["is-active", "--quiet", &unit(uid)]) != 0 {
            eprintln!("The copy closed before it was open");
            return None;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("The copy did not open in a minute");
    None
}

/// The folder a person's copy opens in, in one of its own that they alone
/// can read. Root's: they could put links in theirs, that root would follow.
fn folder(uid: u32) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let own = host::file(OPEN).join(uid.to_string());
    let point = own.join("copy");
    std::fs::create_dir_all(&point)?;
    host::chown(&own, Some(0), Some(0))?;
    std::fs::set_permissions(&own, std::fs::Permissions::from_mode(0o700))?;
    host::set_xattr(&own, acl::NAME, &acl::with_account(0o700, uid, 5))?;
    Ok(point)
}

/// The caller's open copy closed
pub(crate) fn close(uid: u32) -> u8 {
    stop(uid);
    0
}

/// The service of a person's copy stopped (often none is running)
fn stop(uid: u32) {
    let _ = host::program("systemctl")
        .args(["stop", &unit(uid)])
        .stderr(Stdio::null())
        .status();
}

/// After a copy was closed (its service's ExecStopPost): its folder
/// emptied, the drive let go if no other copy is open (a program that uses
/// it now does it at the end)
pub(crate) fn closed(uid: u32) -> u8 {
    let own = host::file(OPEN).join(uid.to_string());
    unmount(&own.join("copy"));
    let _ = std::fs::remove_file(own.join("about"));
    drop(Turn::within(Duration::ZERO));
    0
}

#[cfg(test)]
#[path = "backup_restore_tests.rs"]
mod tests;
