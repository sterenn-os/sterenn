// The versions' names in the boot menu: "Sterenn OS, current version of
// December 27 (F45.20261227.2)", in the system's language, in place of
// "Sterenn OS Polaris (F45.20261227.2) (ostree:0)", which libostree writes
// again at each update and each return to an earlier version.
// sterenn-boot-names.service runs this once those are written.
//
// GRUB reads /boot without its journal: an entry is replaced once its new
// file is whole on the disk, in one step, while libostree's lock keeps every
// other program from writing the menu. On any doubt, the names stay as they
// are: a computer must never lose its boot menu for a nicer one.

use std::fs::File;
use std::io::{Error, ErrorKind, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use sterenn_core::host;
use sterenn_core::i18n::{self, fill, tr};
use sterenn_core::os_release;
use sterenn_core::versions::{is_before, shown_version, version_day};

/// The entries GRUB lists, one file per version on the disk
const ENTRIES: &str = "/boot/loader/entries";

/// The file that libostree, and so bootc and rpm-ostree, locks to change the
/// versions on the disk or their entries
const LOCK: &str = "/sysroot/ostree/lock";

/// How many times the lock is asked for, every tenth of a second
const TRIES: u32 = 50;

/// What to write in the entries
enum Work {
    /// The versions' names
    Names,
    /// The version that runs, without this kernel option. `rpm-ostree kargs`
    /// would write that version a second time, and the earlier one would leave
    /// the disk.
    Without(String),
}

fn main() -> ExitCode {
    i18n::init(&i18n::BOOT);
    let Some(work) = asked(std::env::args().skip(1)) else {
        eprintln!("Usage: sterenn-boot-names [--without <kernel option>]");
        return ExitCode::from(2);
    };
    match run(&work, TRIES) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("The boot menu stays as it is: {error}");
            ExitCode::FAILURE
        }
    }
}

fn asked(mut arguments: impl Iterator<Item = String>) -> Option<Work> {
    match (arguments.next(), arguments.next(), arguments.next()) {
        (None, ..) => Some(Work::Names),
        (Some(word), Some(option), None) if word == "--without" => Some(Work::Without(option)),
        _ => None,
    }
}

fn run(work: &Work, tries: u32) -> std::io::Result<()> {
    // Most times nothing changes: the disk is then left alone
    if matches!(changes(work), Ok(changes) if changes.is_empty()) {
        return Ok(());
    }
    let kind = kind_of_boot()?;
    // (only for this program: the unit has mounts of its own)
    make_writable("remount,bind,rw", "/sysroot")?;
    let _lock = Lock::take(tries)?;
    // (refused while libostree writes there: it freezes /boot)
    make_writable("remount,rw", "/boot")?;
    // Read again: libostree may have written others before the lock
    let changes = changes(work)?;
    write(&changes, kind)?;
    for change in &changes {
        println!("{}", change.done);
    }
    Ok(())
}

/// The entries to write again
fn changes(work: &Work) -> std::io::Result<Vec<Change>> {
    let entries = entries()?;
    match work {
        Work::Names => Ok(renamed(&entries)),
        Work::Without(option) => without(&entries, option),
    }
}

/// The entries whose name is not the right one
fn renamed(entries: &[Entry]) -> Vec<Change> {
    let accents = host::file("/sys/firmware/efi").exists();
    entries
        .iter()
        .zip(names(entries))
        .filter_map(|(entry, name)| {
            let name = drawn(&name?, accents);
            entry.with("title", &name, format!("Named {name}"))
        })
        .collect()
}

/// Each entry of the version that runs that has this kernel option. The other
/// versions keep theirs: "Go back" finds them as they were.
fn without(entries: &[Entry], option: &str) -> std::io::Result<Vec<Change>> {
    let running = version_in("")?;
    let ours: Vec<&Entry> = entries
        .iter()
        .filter(|entry| running.is_some() && entry.version == running)
        .collect();
    if ours.is_empty() {
        return Err(Error::other("it does not have the version that runs"));
    }
    Ok(ours
        .into_iter()
        .filter_map(|entry| {
            let options = field(&entry.text, "options")?;
            let kept: Vec<&str> = options.split(' ').filter(|one| *one != option).collect();
            entry.with("options", &kept.join(" "), format!("Without {option}"))
        })
        .collect())
}

fn make_writable(options: &str, folder: &str) -> std::io::Result<()> {
    let done = host::program("mount")
        .args(["-o", options, folder])
        .status()?;
    if done.success() {
        Ok(())
    } else {
        Err(Error::other(format!("{folder} could not be made writable")))
    }
}

/// libostree's lock, taken and left as libostree does. Meanwhile bootc waits,
/// and rpm-ostree gives up.
struct Lock {
    path: PathBuf,
    _file: File,
}

impl Lock {
    fn take(tries: u32) -> std::io::Result<Lock> {
        let path = host::file(LOCK);
        for _ in 0..tries {
            let file = File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .mode(0o600)
                .open(&path)?;
            if let Some(lock) = Lock::on(file, &path)? {
                return Ok(lock);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(Error::other("another program is changing the versions"))
    }

    /// None when another program holds it, or did when this file was opened:
    /// that one removes the file as it ends, and a lock on a file without a
    /// name would keep nobody out.
    fn on(file: File, path: &Path) -> std::io::Result<Option<Lock>> {
        let ours = host::try_lock(&file)? && file.metadata()?.nlink() > 0;
        Ok(ours.then(|| Lock {
            path: path.to_owned(),
            _file: file,
        }))
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        // While it is still locked: the next one makes its own
        let _ = std::fs::remove_file(&self.path);
    }
}

/// An entry of the boot menu that libostree wrote
struct Entry {
    path: PathBuf,
    text: String,
    /// The highest one starts by itself
    place: u64,
    /// The version of Sterenn OS it starts, None for another system
    version: Option<String>,
}

impl Entry {
    /// This entry to write again with another value on a line, None when it
    /// has that one already, or no such line
    fn with(&self, key: &str, value: &str, done: String) -> Option<Change> {
        if field(&self.text, key)? == value {
            return None;
        }
        let lines = self.text.split_inclusive('\n');
        let text = lines
            .map(|line| match field(line, key) {
                Some(_) => format!("{key} {value}\n"),
                None => line.to_owned(),
            })
            .collect();
        Some(Change {
            path: self.path.clone(),
            text,
            done,
        })
    }
}

/// The entries, the one that starts by itself first
fn entries() -> std::io::Result<Vec<Entry>> {
    let mut found = Vec::new();
    for file in std::fs::read_dir(host::file(ENTRIES))? {
        let path = file?.path();
        if path.extension().is_none_or(|extension| extension != "conf") {
            continue;
        }
        let text = std::fs::read_to_string(&path)?;
        let place = field(&text, "version").and_then(|version| version.parse().ok());
        let folder = field(&text, "options").and_then(|options| {
            options
                .split_whitespace()
                .find_map(|option| option.strip_prefix("ostree="))
        });
        // (written by something else)
        let (Some(place), Some(folder)) = (place, folder) else {
            continue;
        };
        let version = version_in(&format!("/sysroot{folder}"))?;
        found.push(Entry {
            path,
            text,
            place,
            version,
        });
    }
    found.sort_by_key(|entry| std::cmp::Reverse(entry.place));
    Ok(found)
}

/// The version of Sterenn OS whose files are in a folder, "" for the one that
/// runs. An error when it cannot be read: a version of ours taken for another
/// system's would give the others the wrong names.
fn version_in(folder: &str) -> std::io::Result<Option<String>> {
    let file = host::file(&format!("{folder}/usr/lib/os-release"));
    let text = match std::fs::read(&file) {
        Ok(text) => String::from_utf8_lossy(&text).into_owned(),
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::other(format!("{}: {error}", file.display()))),
    };
    let ours = os_release::value(&text, "IMAGE_ID")
        .is_some_and(|image| image == "sterenn" || image.starts_with("sterenn-"));
    Ok(ours
        .then(|| os_release::value(&text, "IMAGE_VERSION"))
        .flatten())
}

/// The value of a line of an entry ("title", "version", "options")
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix([' ', '\t']))
        .map(str::trim)
}

/// The name of each entry, None for one that keeps its own: another
/// system's, a version without a date. All keep theirs when another system
/// starts by itself: none of ours is the current version then.
fn names(entries: &[Entry]) -> Vec<Option<String>> {
    let current = entries.first().and_then(|entry| entry.version.as_deref());
    let mut earlier = 0;
    entries
        .iter()
        .enumerate()
        .map(|(place, entry)| {
            let version = entry.version.as_deref()?;
            let day = version_day(number(version))?;
            let text = if place == 0 {
                tr("Sterenn OS, current version of {} ({version})")
            } else if is_before(number(current?), number(version)) {
                // Left with "Go back", or by itself when it did not start
                tr("Sterenn OS, newer version of {} ({version})")
            } else {
                earlier += 1;
                if earlier == 1 {
                    tr("Sterenn OS, previous version of {} ({version})")
                } else {
                    tr("Sterenn OS, older version of {} ({version})")
                }
            };
            Some(fill(text, &day).replace("{version}", &shown_version(version)))
        })
        .collect()
}

/// The numbers of a version, without what a test build adds
/// (45.20261130-dev.abc1234)
fn number(version: &str) -> &str {
    version.split('-').next().unwrap_or(version)
}

/// A name in the letters the screen has before the system starts: those of
/// Western Europe with UEFI, plain ones for the others ("wrzesnia"), which
/// would leave a hole. No accent at all with an old BIOS.
fn drawn(name: &str, accents: bool) -> String {
    name.chars()
        .map(|c| match c {
            c if c.is_ascii() || (accents && ('\u{a1}'..='\u{ff}').contains(&c)) => c.to_string(),
            '’' => "'".to_owned(),
            'º' => "o".to_owned(),
            // (German's, the only ones: "Maerz")
            'ä' => "ae".to_owned(),
            'ö' => "oe".to_owned(),
            'ü' => "ue".to_owned(),
            c => i18n::fold(&c.to_string()),
        })
        .collect()
}

/// An entry to write again
struct Change {
    path: PathBuf,
    text: String,
    /// What the journal says once it is written
    done: String,
}

impl Change {
    /// The new file, under a name that GRUB does not read, then the earlier
    /// one
    fn aside(&self) -> PathBuf {
        self.path.with_extension("conf.new")
    }
}

/// Writes the entries again. After a power cut at any time, GRUB finds each
/// one whole, named by libostree or by us.
fn write(changes: &[Change], kind: host::FileSystem) -> std::io::Result<()> {
    if changes.is_empty() {
        return Ok(());
    }
    let folder = File::open(host::file(ENTRIES))?;
    let ready = changes
        .iter()
        .try_for_each(prepare)
        .and_then(|()| host::settle(&folder, kind));
    if let Err(error) = ready {
        remove(changes);
        return Err(error);
    }
    let mut named = 0;
    let exchanged = changes.iter().try_for_each(|change| {
        host::exchange(&change.aside(), &change.path)?;
        named += 1;
        Ok(())
    });
    if exchanged.is_err() {
        // All of them or none: some new names among the earlier ones mislead
        for change in &changes[..named] {
            let _ = host::exchange(&change.aside(), &change.path);
        }
    }
    // The earlier files stay as long as the disk may still list them
    host::settle(&folder, kind)?;
    remove(changes);
    exchanged
}

/// The file system of /boot, among those whose writes are known to be where
/// GRUB reads them once settled
fn kind_of_boot() -> std::io::Result<host::FileSystem> {
    let mounts = std::fs::read_to_string(host::file("/proc/self/mountinfo"))?;
    // (the last one covers the others)
    let kind = mounts.lines().rev().find_map(|line| {
        let (mount, source) = line.split_once(" - ")?;
        (mount.split(' ').nth(4) == Some("/boot")).then(|| source.split(' ').next())?
    });
    match kind {
        Some("ext4") => Ok(host::FileSystem::Ext4),
        Some("btrfs") => Ok(host::FileSystem::Btrfs),
        other => Err(Error::other(format!(
            "/boot is not ext4 or btrfs: {}",
            other.unwrap_or("not mounted")
        ))),
    }
}

fn prepare(change: &Change) -> std::io::Result<()> {
    let aside = change.aside();
    // (left by a power cut)
    let _ = std::fs::remove_file(&aside);
    let mut file = File::options()
        .write(true)
        .create_new(true)
        .mode(0o644)
        .open(&aside)?;
    file.write_all(change.text.as_bytes())?;
    file.sync_all()
}

fn remove(changes: &[Change]) {
    for change in changes {
        let _ = std::fs::remove_file(change.aside());
    }
}

#[cfg(test)]
#[path = "boot_names_tests.rs"]
mod tests;
