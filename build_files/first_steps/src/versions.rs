// The versions of Sterenn OS by their numbers (45.20261130.1): as people read
// them, the day each came out, and which came first. For Control Center and
// the names in the boot menu (boot_names.rs).

/// A version as Sterenn OS shows it: F (Fedora) before the release number,
/// as os-release's VERSION and the release notes write it
/// (40-image-info.sh). rpm-ostree and bootc list the image's version label,
/// the number alone (45.20261130.1, also on the versions installed before
/// the F): it is shown as F45.20261130.1. Anything else stays as it is.
pub fn shown_version(version: &str) -> String {
    if version.starts_with(|c: char| c.is_ascii_digit()) {
        format!("F{version}")
    } else {
        version.to_owned()
    }
}

/// Whether a version came out before another one, by their numbers
/// (45.20261130, then 45.20261130.1). Not when one of them has none.
pub fn is_before(version: &str, other: &str) -> bool {
    let numbers = |version: &str| -> Option<Vec<u64>> {
        version.split('.').map(|part| part.parse().ok()).collect()
    };
    numbers(version)
        .zip(numbers(other))
        .is_some_and(|(version, other)| version < other)
}

/// The day a version of Sterenn OS came out, from its number, in the
/// program's language (45.20261127.1: 27 November)
pub fn version_day(version: &str) -> Option<String> {
    let date = version.split('.').nth(1)?;
    if date.len() != 8 || !date.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    crate::days::day(date[4..6].parse().ok()?, date[6..8].parse().ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_as_people_read_it() {
        assert_eq!(shown_version("45.20261130.1"), "F45.20261130.1");
        assert_eq!(shown_version("F45.20261130"), "F45.20261130");
        assert_eq!(shown_version(""), "");
    }

    #[test]
    fn tells_an_earlier_version_from_a_newer_one() {
        assert!(is_before("45.20261224", "45.20261224.1"));
        assert!(is_before("45.20261224.2", "45.20261224.10"));
        assert!(is_before("45.20261231", "46.20261101"));
        assert!(!is_before("45.20261224", "45.20261224"));
        assert!(!is_before("45.20261224.1", "45.20261224"));
        assert!(!is_before("dev-abc1234", "45.20261224"));
    }

    #[test]
    fn the_day_of_a_version() {
        if crate::i18n::language().is_none() {
            assert_eq!(version_day("45.20261127.1").as_deref(), Some("November 27"));
        }
        assert!(version_day("45.20261327.1").is_none());
        assert!(version_day("45.2026112").is_none());
        assert!(version_day("45.2026112x").is_none());
        assert!(version_day("latest").is_none());
    }
}
