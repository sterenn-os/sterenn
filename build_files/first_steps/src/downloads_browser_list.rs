// The browsers whose downloads come to Downloads, as Flathub packages
// them, shared by the engine (its gate, at sign-in and for "Connect…") and
// the window (Settings > Browsers). One extension serves each family: the
// Mozilla-signed file for the browsers based on Firefox, the Chrome Web
// Store's item for those based on Chrome.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    Firefox,
    Chrome,
}

/// A browser, as Flatpak installs it
pub struct Browser {
    /// Its Flatpak id
    pub id: &'static str,
    pub name: &'static str,
    pub family: Family,
    /// Where, in its own folder (~/.var/app/<id>), it looks for the
    /// programs its extensions may start (native messaging hosts). A fork
    /// of Firefox also gets Firefox's own place, in case it kept it.
    pub hosts: &'static [&'static str],
    /// It looks for them where Firefox does (~/.mozilla), which its Flatpak
    /// does not keep: this account's override keeps it in its own folder
    pub keep_mozilla: bool,
}

/// Our item on the Chrome Web Store: empty until it is public, and the
/// browsers based on Chrome stay out until then (their page would not
/// exist)
pub const CHROME_ITEM: &str = "";

/// Our extension for the browsers based on Firefox, signed by Mozilla
pub const FIREFOX_EXTENSION: &str = "/usr/share/sterenn/firefox/sterenn-downloads.xpi";

/// The extension's id for Mozilla, and the name its browser knows the
/// relay by
pub const EXTENSION_ID: &str = "downloads@sterenn-os.github.io";
pub const HOST_NAME: &str = "io.github.sterenn_os.downloads";

/// Where a browser's relay reaches the engine: a folder Flatpak shares with
/// that browser only ($XDG_RUNTIME_DIR/app/<id>); the sockets are
/// sterenn-downloads-browser@<id>.socket
pub const BROWSER_SOCKET: &str = "sterenn-downloads.sock";

const FIREFOX_HOSTS: &[&str] = &[
    ".mozilla/native-messaging-hosts",
    "config/mozilla/native-messaging-hosts",
];

/// In the order Settings shows them
pub const BROWSERS: &[Browser] = &[
    Browser {
        id: "org.mozilla.firefox",
        name: "Firefox",
        family: Family::Firefox,
        hosts: FIREFOX_HOSTS,
        keep_mozilla: false,
    },
    Browser {
        id: "com.google.Chrome",
        name: "Google Chrome",
        family: Family::Chrome,
        hosts: &["config/google-chrome/NativeMessagingHosts"],
        keep_mozilla: false,
    },
    Browser {
        id: "com.brave.Browser",
        name: "Brave",
        family: Family::Chrome,
        hosts: &["config/BraveSoftware/Brave-Browser/NativeMessagingHosts"],
        keep_mozilla: false,
    },
    Browser {
        id: "org.chromium.Chromium",
        name: "Chromium",
        family: Family::Chrome,
        hosts: &["config/chromium/NativeMessagingHosts"],
        keep_mozilla: false,
    },
    Browser {
        id: "com.microsoft.Edge",
        name: "Microsoft Edge",
        family: Family::Chrome,
        hosts: &["config/microsoft-edge/NativeMessagingHosts"],
        keep_mozilla: false,
    },
    Browser {
        id: "com.vivaldi.Vivaldi",
        name: "Vivaldi",
        family: Family::Chrome,
        hosts: &["config/vivaldi/NativeMessagingHosts"],
        keep_mozilla: false,
    },
    // The forks keep their profile in a folder of their own (--persist).
    // LibreWolf and Waterfox look for the cards there, Zen and Floorp in
    // ~/.mozilla as Firefox. Waterfox also sees the real ~/.mozilla,
    // read-only: never a card there.
    Browser {
        id: "app.zen_browser.zen",
        name: "Zen",
        family: Family::Firefox,
        hosts: &[
            ".zen/native-messaging-hosts",
            ".mozilla/native-messaging-hosts",
        ],
        keep_mozilla: true,
    },
    Browser {
        id: "io.gitlab.librewolf-community",
        name: "LibreWolf",
        family: Family::Firefox,
        hosts: &[
            ".librewolf/native-messaging-hosts",
            ".mozilla/native-messaging-hosts",
        ],
        keep_mozilla: false,
    },
    Browser {
        id: "net.waterfox.waterfox",
        name: "Waterfox",
        family: Family::Firefox,
        hosts: &[
            ".waterfox/native-messaging-hosts",
            ".mozilla/native-messaging-hosts",
        ],
        keep_mozilla: false,
    },
    Browser {
        id: "one.ablaze.floorp",
        name: "Floorp",
        family: Family::Firefox,
        hosts: &[
            ".floorp/native-messaging-hosts",
            ".mozilla/native-messaging-hosts",
        ],
        keep_mozilla: true,
    },
];

impl Browser {
    /// Its extension can be had: the Chrome family needs the store's item
    pub fn usable(&self) -> bool {
        self.family == Family::Firefox || !CHROME_ITEM.is_empty()
    }

    /// Installed for everyone or for this account (home: its folder)
    pub fn installed(&self, home: &Path) -> bool {
        [
            Path::new("/var/lib/flatpak/app").to_owned(),
            home.join(".local/share/flatpak/app"),
        ]
        .iter()
        .any(|apps| apps.join(self.id).join("current").exists())
    }
}

/// The browsers whose extension can be had, in Settings' order
pub fn browsers() -> impl Iterator<Item = &'static Browser> {
    BROWSERS.iter().filter(|browser| browser.usable())
}

pub fn browser(id: &str) -> Option<&'static Browser> {
    browsers().find(|browser| browser.id == id)
}

/// The browser's name for a line ("" for a link added here)
pub fn browser_name(id: &str) -> &str {
    BROWSERS
        .iter()
        .find(|browser| browser.id == id)
        .map_or(id, |browser| browser.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_browsers_two_families() {
        assert_eq!(BROWSERS.len(), 10);
        let firefox = BROWSERS.iter().filter(|b| b.family == Family::Firefox);
        assert_eq!(firefox.count(), 5);
        // Only forks of Firefox, which also get a card there
        for browser in BROWSERS.iter().filter(|b| b.keep_mozilla) {
            assert_eq!(browser.family, Family::Firefox);
            assert!(browser.hosts.contains(&".mozilla/native-messaging-hosts"));
        }
        for browser in BROWSERS {
            assert!(!browser.hosts.is_empty(), "{}", browser.id);
            for hosts in browser.hosts {
                assert!(!hosts.starts_with('/') && !hosts.contains(".."), "{hosts}");
            }
            assert_eq!(BROWSERS.iter().filter(|b| b.id == browser.id).count(), 1);
        }
    }

    #[test]
    fn the_chrome_family_waits_for_the_store() {
        assert_eq!(
            browser("com.google.Chrome").is_some(),
            !CHROME_ITEM.is_empty()
        );
        assert!(browser("org.mozilla.firefox").is_some());
        assert!(browser("com.example.Evil").is_none());
        assert_eq!(browser_name("com.brave.Browser"), "Brave");
    }

    #[test]
    fn a_socket_for_each() {
        // The image enables one socket per browser, and checks them
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for script in ["50-services.sh", "99-tests.sh"] {
            let text = std::fs::read_to_string(root.join(script)).unwrap();
            for browser in BROWSERS {
                assert!(text.contains(browser.id), "{script}: {}", browser.id);
            }
        }
    }

    #[test]
    fn installed_for_the_account() {
        let home =
            std::env::temp_dir().join(format!("sterenn-dl-installed-{}", std::process::id()));
        let zen = BROWSERS
            .iter()
            .find(|b| b.id == "app.zen_browser.zen")
            .unwrap();
        let current = home.join(".local/share/flatpak/app/app.zen_browser.zen/current");
        assert!(!zen.installed(&home));
        std::fs::create_dir_all(&current).unwrap();
        assert!(zen.installed(&home));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
