// Control Center: what the rows of more.rs show, read from the computer in
// the background and again after each change (the printers, the disks, the
// battery limit, the NVIDIA edition and its driver key, what is installed,
// the look), and what is known before the first frame, for the menu's
// pages to show the right rows from the start.

use super::*;
use sterenn_apps::host;

/// What the rows show: read in the background, again after each change
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The computer's name (more_name.rs)
    pub(super) name: String,
    /// The printers added (CUPS), the default one first
    pub(super) printers: Vec<Printer>,
    /// The internal data disks (disks.rs)
    pub(super) disks: Vec<crate::disks::Disk>,
    /// Document Scanner is installed
    pub(super) scanner: bool,
    /// LocalSend is installed
    pub(super) localsend: bool,
    /// None: no laptop battery whose charge can be limited
    pub(super) battery_limit: Option<bool>,
    /// None: no NVIDIA graphics card. Some(true): the NVIDIA edition runs
    pub(super) nvidia: Option<bool>,
    /// The NVIDIA edition with Secure Boot on: its driver key, when it is
    /// not enrolled yet
    pub(super) driver_key: Option<DriverKey>,
    pub(super) efi: bool,
    pub(super) fonts: bool,
    pub(super) vms: bool,
    pub(super) flatpark: bool,
    pub(super) dark: bool,
    /// Display: Large (true) or Normal. None when the screens are too small
    /// for Large (display_size.rs)
    pub(super) display: Option<bool>,
    pub(super) bottom_bar: bool,
    /// The top bar and the dock always visible
    pub(super) bars_visible: bool,
    /// The apps of each category installed (numbers of Category::tools())
    pub(super) installed: Vec<BTreeSet<usize>>,
    pub(super) brew: bool,
    /// The disk the files are on (What's inside)
    pub(super) storage: Option<crate::maintenance::Disk>,
    /// The version of Sterenn OS that runs (os-release)
    pub(super) version: Option<String>,
    /// The name of its release ("Polaris", os-release)
    pub(super) release: Option<String>,
    /// The drawing tablets plugged in, and OpenTabletDriver installed
    pub(super) tablets: devices::Tablets,
    pub(super) tablet_driver: bool,
    /// An ASUS laptop: whether ROG Control Center is installed
    pub(super) asus: Option<bool>,
}

/// The computer's name and the tools whose row depends on the computer,
/// known before the first frame from quick reads, so that the pages show
/// the right rows from the start: a row that goes (or comes) once the
/// state is read moves the rows after it. The state, once read, has the
/// last word.
#[derive(Clone, Debug, Default)]
pub(super) struct Present {
    /// The computer's name, at the top of Your computer
    pub(super) name: String,
    /// A laptop battery whose charge can be limited
    pub(super) battery: bool,
    /// Other disks (lsblk: a few milliseconds)
    pub(super) disks: bool,
    /// An NVIDIA card with something to do: its driver to allow, or the
    /// NVIDIA edition to use
    pub(super) nvidia: bool,
    /// A drawing tablet plugged in, or OpenTabletDriver waiting for one
    pub(super) tablet: bool,
    /// A Bluetooth adapter (Devices lists its page of Settings then)
    pub(super) bluetooth: bool,
}

impl Present {
    pub(super) fn read() -> Self {
        // (the computer that runs the tests changes none of their screens)
        if cfg!(test) {
            return Present {
                name: "sterenn".to_owned(),
                ..Present::default()
            };
        }
        Present {
            name: name_view::read(),
            battery: battery_limit_possible(Path::new("/sys/class/power_supply")),
            disks: !crate::disks::read().is_empty(),
            nvidia: match crate::edition::nvidia() {
                Some(true) => driver_key() == Some(DriverKey::Missing),
                Some(false) => true,
                None => false,
            },
            tablet: !devices::Tablets::read().is_empty() || devices::driver_installed(),
            bluetooth: std::fs::read_dir("/sys/class/bluetooth")
                .is_ok_and(|mut adapters| adapters.next().is_some()),
        }
    }
}

/// What `ujust toggle-battery-limit` finds through UPower, read from sysfs
/// at once: a battery of the computer itself (a mouse's or a headset's has
/// the "Device" scope) whose driver can stop the charge
fn battery_limit_possible(power_supply: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(power_supply) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let dir = entry.path();
        let read = |name: &str| {
            std::fs::read_to_string(dir.join(name))
                .map(|value| value.trim().to_owned())
                .unwrap_or_default()
        };
        read("type") == "Battery"
            && read("scope") != "Device"
            && dir.join("charge_control_end_threshold").exists()
    })
}

/// A printer added to CUPS: its name for people, and whether it is the
/// default one
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Printer {
    pub(super) name: String,
    pub(super) default: bool,
}

/// The printers in `LC_ALL=C lpstat -l -p -d`: each "printer QUEUE ..."
/// line, its "Description:" (the name people gave it, else the queue's
/// name), and the "system default destination:" line. The default first.
fn parse_printers(lpstat: &str) -> Vec<Printer> {
    let mut queues: Vec<(String, String)> = Vec::new();
    let mut default = None;
    for line in lpstat.lines() {
        if let Some(rest) = line.strip_prefix("printer ") {
            if let Some(queue) = rest.split_whitespace().next() {
                queues.push((queue.to_owned(), queue.replace('_', " ")));
            }
        } else if let Some(description) = line.trim().strip_prefix("Description:") {
            let description = description.trim();
            if let (Some(last), false) = (queues.last_mut(), description.is_empty()) {
                last.1 = description.to_owned();
            }
        } else if let Some(queue) = line.strip_prefix("system default destination:") {
            default = Some(queue.trim().to_owned());
        }
    }
    let mut printers: Vec<Printer> = queues
        .into_iter()
        .map(|(queue, name)| Printer {
            default: default.as_deref() == Some(queue.as_str()),
            name,
        })
        .collect();
    printers.sort_by_key(|printer| !printer.default);
    printers
}

fn printers() -> Vec<Printer> {
    host::program("lpstat")
        .args(["-l", "-p", "-d"])
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|output| parse_printers(&String::from_utf8_lossy(&output.stdout)))
        .unwrap_or_default()
}

/// The key that signs NVIDIA's driver, when Secure Boot does not know it yet
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriverKey {
    Missing,
    /// Queued: the firmware asks for it at the next restart
    Queued,
}

fn output(program: &str, args: &[&str]) -> String {
    host::program(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default()
}

/// With Secure Boot on, whether the key that signs NVIDIA's driver is
/// enrolled (mokutil reads the firmware's lists, no root needed)
fn driver_key() -> Option<DriverKey> {
    const KEY: &str = "/etc/pki/akmods/certs/akmods-ublue.der";
    if !host::file(KEY).exists()
        || !output("mokutil", &["--sb-state"]).contains("SecureBoot enabled")
    {
        return None;
    }
    if output("mokutil", &["--test-key", KEY]).contains("already enrolled") {
        return None;
    }
    // Queued for the next restart: listed among the keys to enroll
    let queued = host::program("mokutil")
        .args(["--list-new"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    Some(if queued {
        DriverKey::Queued
    } else {
        DriverKey::Missing
    })
}

/// Everything the rows show, read at once (takes a moment: off the
/// window's thread)
pub fn read_state() -> State {
    // What the computer is made of, read once (lspci...): here, in the
    // background, before What's inside's row and page need it
    crate::hardware::hardware();
    // `ujust toggle-battery-limit status` says whether the limit is on, or
    // why there is none
    let battery = output("ujust", &["toggle-battery-limit", "status"]);
    let battery_limit = if battery.contains("Battery limit on") {
        Some(true)
    } else if battery.contains("Battery limit off") {
        Some(false)
    } else {
        None
    };
    let apps = output(
        "flatpak",
        &["list", "--system", "--app", "--columns=application"],
    );
    let has = |id: &str| apps.lines().any(|line| line.trim() == id);
    let data = crate::system::xdg("XDG_DATA_HOME", ".local/share");
    let nvidia = crate::edition::nvidia();
    State {
        name: name_view::read(),
        printers: printers(),
        disks: crate::disks::read(),
        scanner: has(SCANNER),
        localsend: has(LOCALSEND),
        battery_limit,
        nvidia,
        driver_key: if nvidia == Some(true) {
            driver_key()
        } else {
            None
        },
        efi: Path::new("/sys/firmware/efi").exists(),
        fonts: data.join("fonts/microsoft-core-fonts").is_dir(),
        vms: has(VMS),
        flatpark: output("flatpak", &["remotes", "--user", "--columns=name"])
            .lines()
            .any(|line| line.trim() == "flatpark"),
        dark: crate::system::is_dark(),
        display: crate::display_size::state(),
        bottom_bar: crate::layout::bottom_bar(),
        bars_visible: crate::layout::bars_always_visible(),
        installed: CATEGORIES
            .iter()
            .enumerate()
            .map(|(n, category)| {
                let mut installed = if n == DEVELOPMENT {
                    devtools::brew_installed()
                } else {
                    BTreeSet::new()
                };
                installed.extend(category.tools().enumerate().filter_map(
                    |(i, tool)| match tool.kind {
                        ToolKind::Flatpak(app) if has(app) => Some(i),
                        _ => None,
                    },
                ));
                installed
            })
            .collect(),
        brew: devtools::brew_is_ours(),
        storage: crate::maintenance::disk(),
        version: crate::edition::image_version(),
        release: crate::edition::release_name(),
        tablets: devices::Tablets::read(),
        tablet_driver: has(devices::OTD),
        asus: devices::asus(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_apps::host::Host;

    /// The NVIDIA driver's key: asked for only with Secure Boot on and the
    /// key not enrolled yet, and said to be on its way once queued
    #[test]
    fn nvidia_driver_key() {
        const KEY: &str = "/etc/pki/akmods/certs/akmods-ublue.der";
        let host = Host::new("driver-key");
        // (what the firmware's lists say, from the host's folder)
        host.program(
            "mokutil",
            r#"case "$1" in
  --sb-state) cat "$ROOT/secure-boot" ;;
  --test-key) cat "$ROOT/key" ;;
  --list-new) test -e "$ROOT/queued" ;;
esac"#,
        );
        assert_eq!(driver_key(), None);
        assert!(host.calls().is_empty(), "{:?}", host.calls());
        host.write(KEY, "");
        host.write("/secure-boot", "SecureBoot disabled\n");
        assert_eq!(driver_key(), None);
        host.write("/secure-boot", "SecureBoot enabled\n");
        host.write("/key", &format!("{KEY} is already enrolled\n"));
        assert_eq!(driver_key(), None);
        host.write("/key", &format!("{KEY} is not enrolled\n"));
        assert_eq!(driver_key(), Some(DriverKey::Missing));
        host.write("/queued", "");
        assert_eq!(driver_key(), Some(DriverKey::Queued));
        let calls = host.calls();
        assert_eq!(
            calls[..3],
            [
                "mokutil --sb-state",
                "mokutil --sb-state",
                &format!("mokutil --test-key {KEY}"),
            ]
        );
        assert_eq!(calls.last().unwrap(), "mokutil --list-new");
        // Without mokutil, nothing is asked
        std::fs::remove_file(host.path("/bin/mokutil")).unwrap();
        assert_eq!(driver_key(), None);
    }

    /// The printers as CUPS lists them, in English whatever the language
    #[test]
    fn printers_from_cups() {
        let host = Host::new("printers");
        host.write(
            "/lpstat",
            "printer Office is idle.  enabled since Wed 25 Nov 2026\n\
            \tDescription: Brother HL-L2350DW\n\
            system default destination: Office\n",
        );
        host.program(
            "lpstat",
            r#"[ "$LC_ALL" = C ] && [ "$*" = "-l -p -d" ] && cat "$ROOT/lpstat""#,
        );
        assert_eq!(
            super::printers(),
            [Printer {
                name: "Brother HL-L2350DW".into(),
                default: true
            }]
        );
        std::fs::remove_file(host.path("/bin/lpstat")).unwrap();
        assert!(super::printers().is_empty());
    }

    /// The battery tile from sysfs: the computer's battery with a charge
    /// threshold, not a mouse's, not one without
    #[test]
    fn battery_limit_from_sysfs() {
        let root = std::env::temp_dir().join(format!("sterenn-power-{}", std::process::id()));
        let supply = |name: &str, files: &[(&str, &str)]| {
            let dir = root.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            for (file, value) in files {
                std::fs::write(dir.join(file), format!("{value}\n")).unwrap();
            }
        };
        supply("AC", &[("type", "Mains")]);
        supply(
            "hidpp_battery_0",
            &[("type", "Battery"), ("scope", "Device")],
        );
        supply("BAT0", &[("type", "Battery")]);
        assert!(!battery_limit_possible(&root));
        supply("hidpp_battery_0", &[("charge_control_end_threshold", "80")]);
        assert!(!battery_limit_possible(&root));
        supply("BAT0", &[("charge_control_end_threshold", "100")]);
        assert!(battery_limit_possible(&root));
        assert!(!battery_limit_possible(&root.join("missing")));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn printers() {
        assert!(parse_printers("").is_empty());
        assert!(parse_printers("no system default destination\n").is_empty());
        let lpstat = "printer Brother_HL_L2350DW is idle.  enabled since Wed 25 Nov 2026\n\
            \tForm mounts:\n\
            \tDescription: Brother HL-L2350DW\n\
            \tLocation: Office\n\
            printer HP_LaserJet_M110w is idle.  enabled since Wed 25 Nov 2026\n\
            \tDescription: HP LaserJet M110w\n\
            printer Label is idle.  enabled since Wed 25 Nov 2026\n\
            \tDescription:\n\
            system default destination: HP_LaserJet_M110w\n";
        assert_eq!(
            parse_printers(lpstat),
            vec![
                Printer {
                    name: "HP LaserJet M110w".into(),
                    default: true
                },
                Printer {
                    name: "Brother HL-L2350DW".into(),
                    default: false
                },
                Printer {
                    name: "Label".into(),
                    default: false
                },
            ]
        );
    }
}
