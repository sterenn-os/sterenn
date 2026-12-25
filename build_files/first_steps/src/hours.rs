//! The hours of the day as a person reads them: "20:30", or "8:30 PM" for
//! an account whose panel clock shows that. COSMIC keeps the choice, and
//! sterenn-user-defaults sets the 24-hour clock in every language but US
//! English.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The 24-hour clock setting of the panel, in ~/.config/cosmic
const SETTING: &str = "cosmic/com.system76.CosmicAppletTime/v1/military_time";

static TWELVE: AtomicBool = AtomicBool::new(false);

/// Shows the hours as the account's panel clock does. A program calls it
/// once, as it starts.
pub fn follow_session() {
    let folder = |name: &str, under: &str| {
        std::env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(|value| Path::new(&value).join(under))
    };
    let setting = folder("XDG_CONFIG_HOME", "")
        .or_else(|| folder("HOME", ".config"))
        .map(|config: PathBuf| config.join(SETTING))
        .and_then(|path| std::fs::read_to_string(path).ok());
    let locale = ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|value| !value.is_empty()));
    set_twelve(twelve(setting.as_deref(), locale.as_deref()));
}

/// Whether the hours go to twelve: the account's setting, else (none is
/// written for US English, and the service of the parental controls has no
/// account) the language
fn twelve(setting: Option<&str>, locale: Option<&str>) -> bool {
    match setting.map(str::trim) {
        Some("true") => false,
        Some("false") => true,
        _ => locale.is_some_and(|locale| locale.starts_with("en_US")),
    }
}

pub fn set_twelve(twelve: bool) {
    TWELVE.store(twelve, Ordering::Relaxed);
}

pub fn twelve_hours() -> bool {
    TWELVE.load(Ordering::Relaxed)
}

/// A minute of the day (0 to 1439): "20:30" or "8:30 PM"
pub fn clock(minute: u32) -> String {
    written(minute, twelve_hours())
}

fn written(minute: u32, twelve: bool) -> String {
    let (hour, minute) = (minute / 60, minute % 60);
    if twelve {
        // (a no-break space)
        let half = if hour % 24 < 12 { "AM" } else { "PM" };
        format!("{}:{minute:02}\u{a0}{half}", (hour + 11) % 12 + 1)
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

/// "18:02", as the date command gives it, as a person reads it
pub fn read(clock: &str) -> Option<String> {
    let (hour, minute) = clock.trim().split_once(':')?;
    let (hour, minute): (u32, u32) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then(|| self::clock(hour * 60 + minute))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_hours_and_twenty_four() {
        for (minute, short, long) in [
            (0, "12:00\u{a0}AM", "00:00"),
            (7 * 60, "7:00\u{a0}AM", "07:00"),
            (12 * 60 + 5, "12:05\u{a0}PM", "12:05"),
            (20 * 60 + 30, "8:30\u{a0}PM", "20:30"),
            (24 * 60, "12:00\u{a0}AM", "24:00"),
        ] {
            assert_eq!(written(minute, true), short);
            assert_eq!(written(minute, false), long);
        }
    }

    #[test]
    fn the_setting_then_the_language() {
        assert!(!twelve(Some("true\n"), Some("en_US.UTF-8")));
        assert!(twelve(Some("false"), Some("fr_FR.UTF-8")));
        assert!(twelve(None, Some("en_US.UTF-8")));
        assert!(!twelve(None, Some("en_GB.UTF-8")));
        assert!(!twelve(None, None));
    }

    #[test]
    fn from_the_date_command() {
        assert_eq!(read("18:02\n").as_deref(), Some("18:02"));
        assert_eq!(read("25:02"), None);
        assert_eq!(read(""), None);
    }
}
