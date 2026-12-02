// The desktop's layout, shared by the tour (main.rs) and Sterenn OS Tools
// (more.rs), like the layout page of COSMIC's own first-run assistant:
//
//   - Panel and dock: Sterenn OS's default, close to the Mac.
//   - One bar at the bottom: the app library, launcher and workspaces
//     buttons, the open windows, then the status icons and the clock; no
//     dock. Close to Windows.
//
// Only the panel's place, its width, whether it hides, its applets and
// whether the dock exists are written to the person's settings; going back
// to the default removes them, so the rest of their panel settings stay.

use std::path::{Path, PathBuf};

const PANELS: &str = "com.system76.CosmicPanel";
const PANEL: &str = "com.system76.CosmicPanel.Panel";
const DOCK: &str = "com.system76.CosmicPanel.Dock";

/// The bottom bar's applets: those of COSMIC's own "Bottom panel" layout
/// (cosmic-initial-setup res/layouts/bottom-panel), the app library, the
/// launcher and the workspaces buttons in the order of the top panel's
/// (20-cosmic.sh): the app library first, like a Start button; and as in
/// the top panel, a child's time left first on the right
/// (parental_panel.rs, nothing for other accounts)
const BOTTOM_WINGS: &str = r#"Some(([
    "com.system76.CosmicPanelAppButton",
    "com.system76.CosmicPanelLauncherButton",
    "com.system76.CosmicPanelWorkspacesButton",
    "com.system76.CosmicAppList",
    "com.system76.CosmicAppletMinimize",
], [
    "io.github.sterenn_os.ParentalControls.Panel",
    "com.system76.CosmicAppletInputSources",
    "com.system76.CosmicAppletStatusArea",
    "com.system76.CosmicAppletA11y",
    "com.system76.CosmicAppletTiling",
    "com.system76.CosmicAppletAudio",
    "com.system76.CosmicAppletBluetooth",
    "com.system76.CosmicAppletNetwork",
    "com.system76.CosmicAppletBattery",
    "com.system76.CosmicAppletNotifications",
    "com.system76.CosmicAppletTime",
    "com.system76.CosmicAppletPower",
]))"#;

/// The settings the bottom bar changes: (config, key, value). Unlike the
/// top bar, it spans the whole width of the screen and always stays
/// visible, as in COSMIC's layout.
const BOTTOM: &[(&str, &str, &str)] = &[
    (PANELS, "entries", "[\n    \"Panel\",\n]"),
    (PANEL, "anchor", "Bottom"),
    (PANEL, "expand_to_edges", "true"),
    (PANEL, "autohide", "Never"),
    (PANEL, "exclusive_zone", "true"),
    (PANEL, "plugins_center", "Some([])"),
    (PANEL, "plugins_wings", BOTTOM_WINGS),
];

/// A setting of the person's, under their settings folder (`base`,
/// ~/.config)
fn setting(base: &Path, id: &str, key: &str) -> PathBuf {
    base.join("cosmic").join(id).join("v1").join(key)
}

/// Writes one setting of the person's (a temporary file renamed over it,
/// so the panel never reads half of it). The error says which file and why,
/// for the card that tells it did not work (failure.rs).
fn write(base: &Path, id: &str, key: &str, value: &str) -> Result<(), String> {
    let path = setting(base, id, key);
    let tmp = path.with_file_name(format!(".{key}.tmp"));
    path.parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&tmp, value))
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|error| told(&path, &error))
}

/// A file that could not be written or removed, and why
fn told(path: &Path, error: &std::io::Error) -> String {
    let error = format!("{}: {error}", path.display());
    eprintln!("{error}");
    error
}

fn always_visible(base: &Path, id: &str) -> bool {
    std::fs::read_to_string(setting(base, id, "autohide"))
        .is_ok_and(|value| value.trim() == "Never")
}

/// The top bar and the dock both always visible, or hidden when a window
/// covers them (Sterenn OS's default, as COSMIC Settings' "Automatically
/// hide" of each). Tools only.
pub fn bars_always_visible() -> bool {
    bars_visible(&crate::system::config_dir())
}

fn bars_visible(base: &Path) -> bool {
    always_visible(base, PANEL) && always_visible(base, DOCK)
}

/// Both bars at once, with both keys COSMIC Settings' toggles write: a bar
/// that keeps its exclusive zone keeps windows off it, so it never hides.
pub fn set_bars_always_visible(visible: bool) -> Result<(), String> {
    write_bars(&crate::system::config_dir(), visible)
}

/// (every setting is tried; the first error is the one told)
fn write_bars(base: &Path, visible: bool) -> Result<(), String> {
    let (autohide, exclusive) = if visible {
        ("Never", "true")
    } else {
        ("OnOverlap", "false")
    };
    let mut done = Ok(());
    for id in [PANEL, DOCK] {
        done = done.and(write(base, id, "autohide", autohide));
        done = done.and(write(base, id, "exclusive_zone", exclusive));
    }
    done
}

/// Whether the desktop has one bar at the bottom (no dock)
pub fn bottom_bar() -> bool {
    is_bottom_bar(&crate::system::config_dir())
}

fn is_bottom_bar(base: &Path) -> bool {
    let read = |id, key| {
        std::fs::read_to_string(setting(base, id, key))
            .map(|value| value.trim().to_owned())
            .unwrap_or_default()
    };
    read(PANEL, "anchor") == "Bottom" && !read(PANELS, "entries").contains("Dock")
}

/// Switches the layout. The panel follows its settings as they change; it
/// is restarted too, as COSMIC's assistant does, for the applets that only
/// load when it starts.
pub fn set_bottom_bar(bottom: bool) -> Result<(), String> {
    let done = write_layout(&crate::system::config_dir(), bottom);
    let _ = std::process::Command::new("pkill")
        .args(["-x", "cosmic-panel"])
        .status();
    done
}

/// Writes the settings of the bottom bar, or removes them for the default
/// (panel and dock). Every setting is tried; the first error is the one
/// told.
fn write_layout(base: &Path, bottom: bool) -> Result<(), String> {
    let mut done = Ok(());
    for (id, key, value) in BOTTOM {
        let path = setting(base, id, key);
        if bottom {
            done = done.and(write(base, id, key, value));
        } else {
            match std::fs::remove_file(&path) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                    done = done.and(Err(told(&path, &error)));
                }
                _ => {}
            }
        }
    }
    // Back to the top bar: it stays visible with the dock, as the person
    // chose them (Tools' "Panel and dock always visible")
    if !bottom && always_visible(base, DOCK) {
        done = done.and(write(base, PANEL, "autohide", "Never"));
        done = done.and(write(base, PANEL, "exclusive_zone", "true"));
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings folder of its own for one test
    fn folder(name: &str) -> PathBuf {
        let base =
            std::env::temp_dir().join(format!("sterenn-layout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        base
    }

    /// Every file under a folder, with its text
    fn files(base: &Path) -> Vec<(String, String)> {
        fn walk(dir: &Path, base: &Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, base, found);
                } else {
                    let name = path.strip_prefix(base).unwrap().display().to_string();
                    found.push((name, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut found = Vec::new();
        walk(base, base, &mut found);
        found.sort();
        found
    }

    /// One bar at the bottom and back: the default layout leaves none of
    /// the bar's settings behind, and the person's other panel settings stay
    #[test]
    fn switches_to_the_bottom_bar_and_back() {
        let base = folder("switch");
        assert!(!is_bottom_bar(&base));
        // A setting of the person's that the layout does not own
        assert!(write(&base, PANEL, "size", "M").is_ok());
        let before = files(&base);

        assert!(write_layout(&base, true).is_ok());
        assert!(is_bottom_bar(&base));
        let read = |id, key| std::fs::read_to_string(setting(&base, id, key)).unwrap();
        assert_eq!(read(PANEL, "anchor"), "Bottom");
        assert_eq!(read(PANEL, "autohide"), "Never");
        assert!(!read(PANELS, "entries").contains("Dock"));
        assert_eq!(read(PANEL, "size"), "M");
        // No temporary file left next to the settings
        assert!(files(&base).iter().all(|(name, _)| !name.ends_with(".tmp")));
        // Twice is the same
        let bottom = files(&base);
        assert!(write_layout(&base, true).is_ok());
        assert_eq!(files(&base), bottom);

        assert!(write_layout(&base, false).is_ok());
        assert!(!is_bottom_bar(&base));
        assert_eq!(files(&base), before);
        // The default again, when it already is
        assert!(write_layout(&base, false).is_ok());
        assert_eq!(files(&base), before);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// "Panel and dock always visible" survives a trip to the bottom bar,
    /// which takes over the panel's settings while it is there
    #[test]
    fn keeps_the_bars_visible_through_the_bottom_bar() {
        let base = folder("visible");
        assert!(!bars_visible(&base));
        assert!(write_bars(&base, true).is_ok());
        assert!(bars_visible(&base));
        assert!(write_layout(&base, true).is_ok());
        assert!(write_layout(&base, false).is_ok());
        assert!(bars_visible(&base));

        // Hidden when a window covers them: the bottom bar always shows,
        // and going back does not leave the panel always visible
        assert!(write_bars(&base, false).is_ok());
        assert!(!bars_visible(&base));
        assert!(write_layout(&base, true).is_ok());
        assert!(always_visible(&base, PANEL));
        assert!(write_layout(&base, false).is_ok());
        assert!(!always_visible(&base, PANEL));
        assert!(!bars_visible(&base));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The bar's applets are written as COSMIC's panel reads them: two
    /// lists of names, the three buttons first
    #[test]
    fn writes_the_applets_of_the_bottom_bar() {
        let (left, right): (Vec<String>, Vec<String>) =
            ron::from_str::<Option<(Vec<String>, Vec<String>)>>(BOTTOM_WINGS)
                .expect("plugins_wings")
                .expect("two lists");
        assert_eq!(
            left[..3],
            [
                "com.system76.CosmicPanelAppButton",
                "com.system76.CosmicPanelLauncherButton",
                "com.system76.CosmicPanelWorkspacesButton",
            ]
        );
        assert!(left.contains(&"com.system76.CosmicAppList".to_owned()));
        assert_eq!(right.last().unwrap(), "com.system76.CosmicAppletPower");
        // A child's time left, as in the top panel (20-cosmic.sh)
        assert_eq!(right[0], "io.github.sterenn_os.ParentalControls.Panel");
        let mut all: Vec<&String> = left.iter().chain(&right).collect();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), left.len() + right.len(), "an applet twice");
        // The other values, as COSMIC writes them
        for (_, key, value) in BOTTOM {
            match *key {
                "entries" => assert_eq!(
                    ron::from_str::<Vec<String>>(value).expect("entries"),
                    ["Panel"]
                ),
                "plugins_center" => assert_eq!(
                    ron::from_str::<Option<Vec<String>>>(value).expect("plugins_center"),
                    Some(Vec::new())
                ),
                "expand_to_edges" | "exclusive_zone" => assert_eq!(*value, "true"),
                _ => {}
            }
        }
    }
}
