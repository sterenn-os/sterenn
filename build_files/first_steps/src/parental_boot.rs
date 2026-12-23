// The boot menu's lock, while a child account has rules. Anyone at the
// keyboard can open the boot menu and edit an entry, which gives root
// before the rules apply. GRUB then asks for a name and a password to edit
// an entry or open its command line, and for nothing to start one: neither
// the usual version nor the earlier one.
//
// Nobody has that password: the hash is random. A parent who wants to edit
// entries chooses one with `sudo grub2-setpassword`, which replaces this
// file (a file that is not ours is never touched).

use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use sterenn_core::host;

const FOLDER: &str = "/boot/grub2";
/// Where GRUB's configuration reads its password from (Fedora's 01_users)
const PASSWORD: &str = "/boot/grub2/user.cfg";
const OURS: &str = "# Sterenn OS parental controls: nobody has this password.\n\
                    # To choose one: sudo grub2-setpassword\n";

/// Whether GRUB would still start every entry of these configuration files
/// without a password. Those of the versions of the system (blscfg) always
/// start, one written out (another system's) only with --unrestricted. The
/// firmware settings also have their own key when the computer starts.
fn starts_freely(config: &str) -> bool {
    config
        .lines()
        .map(str::trim_start)
        .filter(|line| line.starts_with("menuentry ") || line.starts_with("submenu "))
        .all(|line| line.contains("--unrestricted") || line.contains("uefi-firmware"))
}

/// Locks the boot menu, or unlocks it once no account has rules. True when
/// something changed.
pub(super) fn lock(children: bool) -> std::io::Result<bool> {
    let read = |path: &str| std::fs::read_to_string(host::file(path)).unwrap_or_default();
    let now = read(PASSWORD);
    let ours = now.starts_with(OURS);
    if !children {
        if ours {
            std::fs::remove_file(host::file(PASSWORD))?;
        }
        return Ok(ours);
    }
    let config = read("/boot/grub2/grub.cfg");
    if !now.is_empty() || !config.contains("user.cfg") {
        return Ok(false);
    }
    if !starts_freely(&config) || !starts_freely(&read("/boot/grub2/custom.cfg")) {
        return Err(std::io::Error::other(
            "it has an entry that would ask for the password to start",
        ));
    }
    let mut random = [0u8; 128];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02X}")).collect() };
    let (salt, hash) = random.split_at(64);
    // Whole or not at all, even if the power fails now
    let new = host::file(&format!("{PASSWORD}.new"));
    let _ = std::fs::remove_file(&new);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&new)?;
    writeln!(
        file,
        "{OURS}GRUB2_PASSWORD=grub.pbkdf2.sha512.10000.{}.{}",
        hex(salt),
        hex(hash)
    )?;
    file.sync_all()?;
    std::fs::rename(&new, host::file(PASSWORD))?;
    std::fs::File::open(host::file(FOLDER))?.sync_all()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// bootupd's configuration, then grub2-mkconfig's with another system
    const STATIC: &str = "if [ -f ${prefix}/user.cfg ]; then\n  source ${prefix}/user.cfg\nfi\n\
        blscfg\nmenuentry 'UEFI Firmware Settings' $menuentry_id_option 'uefi-firmware' {\n";
    const DUAL: &str = "source ${prefix}/user.cfg\nblscfg\n  menuentry 'Other' --class os {\n";

    #[test]
    fn only_while_an_account_has_rules() {
        let host = host::Host::new("boot-lock");
        host.write("/boot/grub2/grub.cfg", STATIC);
        assert!(!lock(false).unwrap());
        assert!(lock(true).unwrap());
        let path = host.path(PASSWORD);
        let written = std::fs::read_to_string(&path).unwrap();
        let hash = written
            .strip_prefix(OURS)
            .and_then(|text| text.strip_prefix("GRUB2_PASSWORD=grub.pbkdf2.sha512.10000."))
            .and_then(|text| text.trim_end().split_once('.'))
            .unwrap();
        assert_eq!((hash.0.len(), hash.1.len()), (128, 128));
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        // Once is enough, and it goes with the last rules
        assert!(!lock(true).unwrap());
        assert!(lock(false).unwrap());
        assert!(!host.exists(PASSWORD));
    }

    #[test]
    fn leaves_a_password_someone_chose() {
        let host = host::Host::new("boot-lock-own");
        host.write("/boot/grub2/grub.cfg", STATIC);
        host.write(PASSWORD, "GRUB2_PASSWORD=grub.pbkdf2.sha512.10000.AA.BB\n");
        assert!(!lock(true).unwrap());
        assert!(!lock(false).unwrap());
        assert!(host.exists(PASSWORD));
    }

    /// Another system in the menu keeps starting without a password, and a
    /// computer without this GRUB is left alone
    #[test]
    fn never_in_the_way_of_a_start() {
        let host = host::Host::new("boot-lock-dual");
        assert!(!lock(true).unwrap());
        host.write("/boot/grub2/grub.cfg", DUAL);
        assert!(lock(true).is_err());
        host.write("/boot/grub2/grub.cfg", STATIC);
        host.write("/boot/grub2/custom.cfg", "menuentry 'Mine' {\n");
        assert!(lock(true).is_err());
        host.write(
            "/boot/grub2/custom.cfg",
            "menuentry 'Mine' --unrestricted {\n",
        );
        assert!(lock(true).unwrap());
    }
}
