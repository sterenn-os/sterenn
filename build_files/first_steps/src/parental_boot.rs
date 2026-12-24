// The boot menu's lock, while a child account has rules. Anyone at the
// keyboard can open the boot menu and edit an entry, which gives root
// before the rules apply. GRUB then asks for a name (root) and a password
// to edit an entry or open its command line, and for nothing to start one.
//
// Nobody has that password: the hash is random. An administrator can choose
// one (guide, parental.txt), and a file that is not ours is never touched.
//
// Installed systems mount /boot read-only. The service only looks at what
// there is to change: sterenn-boot-menu@lock.service, or @unlock.service,
// changes it, in mounts of its own.

use std::io::{Error, ErrorKind, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use sterenn_core::host;

const FOLDER: &str = "/boot/grub2";
/// Where GRUB's configuration reads its password from (Fedora's 01_users)
const PASSWORD: &str = "/boot/grub2/user.cfg";
/// The first line of the file when it is ours
const OURS: &str = "# Sterenn OS parental controls: nobody has this password.\n";
const HELP: &str = "# To choose one: sudo mount -o remount,rw /boot, then sudo grub2-setpassword\n";

/// What the boot menu still needs
#[derive(Debug, PartialEq)]
pub(super) enum Change {
    Lock,
    Unlock,
}

/// Whether GRUB would still start every entry of these configuration files
/// without a password. Those of the versions of the system (blscfg) always
/// start, one written out (another system's) only with --unrestricted. The
/// firmware settings also have their own key when the computer starts.
fn starts_freely(config: &str) -> bool {
    config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter(|line| {
            line.split(|c: char| c.is_whitespace() || ";{}".contains(c))
                .any(|word| word == "menuentry" || word == "submenu")
        })
        .all(|line| line.contains("--unrestricted") || line.contains("uefi-firmware"))
}

/// Whether an administrator's own menu (custom.cfg) reads other files, with
/// entries that starts_freely does not see
fn reads_others(config: &str) -> bool {
    const READ: [&str; 7] = [
        "source",
        ".",
        "configfile",
        "normal",
        "extract_entries_source",
        "extract_entries_configfile",
        "legacy_configfile",
    ];
    config
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .any(|line| {
            line.split(|c: char| c.is_whitespace() || ";{}&|".contains(c))
                .any(|word| READ.contains(&word))
        })
}

/// A file of GRUB's as text, empty when there is none
fn read(path: &str) -> std::io::Result<String> {
    match std::fs::read(host::file(path)) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

/// What to change for the menu to be locked while accounts have rules
/// (`children`), and only then. An error when it cannot be locked.
pub(super) fn to_change(children: bool) -> std::io::Result<Option<Change>> {
    let now = read(PASSWORD)?;
    let ours = now.starts_with(OURS);
    if !children {
        return Ok(ours.then_some(Change::Unlock));
    }
    let config = read("/boot/grub2/grub.cfg")?;
    let custom = read("/boot/grub2/custom.cfg")?;
    let freely = starts_freely(&config) && starts_freely(&custom) && !reads_others(&custom);
    let set = now.contains("GRUB2_PASSWORD=");
    if ours && (set || !freely) {
        // (another system added since)
        return Ok((!freely).then_some(Change::Unlock));
    }
    if set {
        return Ok(None);
    }
    // (ours without its password: damaged, written again)
    if !(now.is_empty() || ours) || !config.contains("user.cfg") {
        return Err(Error::other("its password cannot be set here"));
    }
    if !freely {
        return Err(Error::other(
            "one of its entries may ask for the password to start",
        ));
    }
    Ok(Some(Change::Lock))
}

/// `sterenn-parental-daemon boot-menu lock|unlock`, for the unit
pub(super) fn command(action: Option<&String>) -> i32 {
    let children = match action.map(String::as_str) {
        Some("lock") => true,
        Some("unlock") => false,
        _ => {
            eprintln!("Usage: sterenn-parental-daemon boot-menu lock|unlock");
            return 2;
        }
    };
    match to_change(children).and_then(|change| change.map_or(Ok(()), make)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("The boot menu stays as it is: {error}");
            1
        }
    }
}

/// Writes the password, or takes it away
fn make(change: Change) -> std::io::Result<()> {
    let writable = host::program("mount")
        .args(["-o", "remount,rw", "/boot"])
        .status()?;
    if !writable.success() {
        return Err(Error::other("/boot could not be made writable"));
    }
    match change {
        Change::Lock => write()?,
        Change::Unlock => std::fs::remove_file(host::file(PASSWORD))?,
    }
    std::fs::File::open(host::file(FOLDER))?.sync_all()
}

/// Whole or not at all, even if the power fails now
fn write() -> std::io::Result<()> {
    let mut random = [0u8; 128];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02X}")).collect() };
    let (salt, hash) = random.split_at(64);
    let new = host::file(&format!("{PASSWORD}.new"));
    let _ = std::fs::remove_file(&new);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    writeln!(
        file,
        "{OURS}{HELP}GRUB2_PASSWORD=grub.pbkdf2.sha512.10000.{}.{}",
        hex(salt),
        hex(hash)
    )?;
    file.sync_all()?;
    std::fs::rename(&new, host::file(PASSWORD))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// bootupd's configuration, then grub2-mkconfig's with another system
    const STATIC: &str = "if [ -f ${prefix}/user.cfg ]; then\n  source ${prefix}/user.cfg\nfi\n\
        blscfg\nmenuentry 'UEFI Firmware Settings' $menuentry_id_option 'uefi-firmware' {\n";
    const DUAL: &str = "source ${prefix}/user.cfg\nblscfg\n  menuentry 'Other' --class os {\n";

    fn run(action: &str) -> i32 {
        command(Some(&action.to_owned()))
    }

    #[test]
    fn only_while_an_account_has_rules() {
        let host = host::Host::new("boot-lock");
        host.program("mount", "exit 0");
        host.write("/boot/grub2/grub.cfg", STATIC);
        assert_eq!(to_change(false).unwrap(), None);
        assert_eq!(to_change(true).unwrap(), Some(Change::Lock));
        assert_eq!(run("lock"), 0);
        let path = host.path(PASSWORD);
        let written = std::fs::read_to_string(&path).unwrap();
        let hash = written
            .strip_prefix(OURS)
            .and_then(|text| text.strip_prefix(HELP))
            .and_then(|text| text.strip_prefix("GRUB2_PASSWORD=grub.pbkdf2.sha512.10000."))
            .and_then(|text| text.trim_end().split_once('.'))
            .unwrap();
        assert_eq!((hash.0.len(), hash.1.len()), (128, 128));
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        // Damaged, without the password: written again
        std::fs::write(&path, format!("{OURS}{HELP}")).unwrap();
        assert_eq!(to_change(true).unwrap(), Some(Change::Lock));
        assert_eq!(run("lock"), 0);
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("GRUB2_PASSWORD="));
        // Once is enough, and it goes with the last rules
        assert_eq!(to_change(true).unwrap(), None);
        assert_eq!(run("lock"), 0);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), written);
        assert_eq!(to_change(false).unwrap(), Some(Change::Unlock));
        assert_eq!(run("unlock"), 0);
        assert!(!host.exists(PASSWORD));
        // /boot is only made writable for a change
        assert_eq!(host.calls(), ["mount -o remount,rw /boot"; 3]);
    }

    /// A /boot that stays read-only is said, and nothing is half written
    #[test]
    fn says_when_it_cannot_write() {
        let host = host::Host::new("boot-lock-read-only");
        host.program("mount", "exit 32");
        host.write("/boot/grub2/grub.cfg", STATIC);
        assert_eq!(run("lock"), 1);
        assert!(!host.exists(PASSWORD));
        assert_eq!(command(None), 2);
    }

    #[test]
    fn leaves_a_password_someone_chose() {
        let host = host::Host::new("boot-lock-own");
        host.write("/boot/grub2/grub.cfg", STATIC);
        let path = host.write(PASSWORD, "");
        // (whatever the encoding of what comes with it)
        std::fs::write(
            &path,
            b"# cl\xe9\nGRUB2_PASSWORD=grub.pbkdf2.sha512.1.A.B\n",
        )
        .unwrap();
        assert_eq!(to_change(true).unwrap(), None);
        assert_eq!(to_change(false).unwrap(), None);
        assert_eq!((run("lock"), run("unlock")), (0, 0));
        assert!(host.exists(PASSWORD));
        // Their file without a password: left alone, and said
        std::fs::write(&path, "# mine\n").unwrap();
        assert!(to_change(true).is_err());
        assert_eq!(to_change(false).unwrap(), None);
    }

    /// Another system in the menu keeps starting without a password, also
    /// one added once the menu is locked. A computer without this GRUB is
    /// left alone.
    #[test]
    fn never_in_the_way_of_a_start() {
        let host = host::Host::new("boot-lock-dual");
        host.program("mount", "exit 0");
        assert!(to_change(true).is_err());
        host.write("/boot/grub2/grub.cfg", DUAL);
        assert!(to_change(true).is_err());
        assert_eq!(run("lock"), 1);
        host.write("/boot/grub2/grub.cfg", STATIC);
        for entry in [
            "menuentry 'Mine' {\n",
            "\tmenuentry\t'Mine' {\n",
            "source $prefix/mine.cfg\n",
            "  configfile (hd1,gpt2)/grub/grub.cfg\n",
            "if true; then menuentry 'Mine' {\n",
        ] {
            host.write("/boot/grub2/custom.cfg", entry);
            assert!(to_change(true).is_err(), "{entry}");
        }
        host.write(
            "/boot/grub2/custom.cfg",
            "# menuentry\n# source x\nset source=\"1\"\nmenuentry 'Mine' --unrestricted {\n",
        );
        assert_eq!(run("lock"), 0);
        assert_eq!(to_change(true).unwrap(), None);
        host.write("/boot/grub2/custom.cfg", "menuentry 'Mine' {\n");
        assert_eq!(to_change(true).unwrap(), Some(Change::Unlock));
        // (also a file of ours that lost its password)
        let whole = std::fs::read_to_string(host.path(PASSWORD)).unwrap();
        host.write(PASSWORD, OURS);
        assert_eq!(to_change(true).unwrap(), Some(Change::Unlock));
        host.write(PASSWORD, &whole);
        assert_eq!(run("lock"), 0);
        assert!(!host.exists(PASSWORD));
    }
}
