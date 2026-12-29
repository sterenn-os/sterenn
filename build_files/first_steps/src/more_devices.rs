// Control Center: what some devices need beyond Linux's own drivers. A
// drawing tablet: the tablets plugged in (udev marks their pen as a tablet,
// as COSMIC Settings finds them), the USB tablets no driver took, and
// OpenTabletDriver for their buttons. An ASUS laptop: ROG Control Center
// for its fans, keyboard lighting and performance.

use super::*;
use sterenn_apps::host;

/// OpenTabletDriver, installed for every account. Its daemon starts in every
/// session (sterenn-opentabletdriver.service)
pub(super) const OTD: &str = "net.opentabletdriver.OpenTabletDriver";
/// ROG Control Center, installed for every account by `ujust install-asus`
const ROG: &str = "/usr/local/bin/rog-control-center";

/// USB makers of drawing tablets: Wacom, Huion and Gaomon, XP-Pen,
/// UC-Logic (Parblo and others), Veikk
const MAKERS: &[&str] = &["056a", "256c", "28bd", "5543", "2feb"];

/// The drawing tablets plugged in
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tablets {
    /// Those a driver took, by name ("Wacom One by Wacom M")
    pub(super) known: Vec<String>,
    /// USB devices of tablet makers when no driver took one
    pub(super) unknown: Vec<String>,
}

impl Tablets {
    pub(super) fn read() -> Self {
        read_in(&host::file("/sys"), &host::file("/run/udev/data"))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.known.is_empty() && self.unknown.is_empty()
    }

    /// The first one's name
    fn name(&self) -> Option<&str> {
        self.known
            .iter()
            .chain(&self.unknown)
            .next()
            .map(String::as_str)
    }
}

fn read_in(sys: &Path, udev: &Path) -> Tablets {
    let read = |path: &Path| {
        std::fs::read_to_string(path)
            .map(|text| text.trim().to_owned())
            .unwrap_or_default()
    };
    let mut known = Vec::new();
    for entry in std::fs::read_dir(sys.join("class/input"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let dir = entry.path();
        // eventN: its udev record is c<major>:<minor>
        let dev = read(&dir.join("dev"));
        if dev.is_empty() {
            continue;
        }
        let record = read(&udev.join(format!("c{dev}")));
        let has = |key: &str| record.lines().any(|line| line == format!("E:{key}=1"));
        if !has("ID_INPUT_TABLET") || has("ID_INPUT_TABLET_PAD") {
            continue;
        }
        let name = pen_name(&read(&dir.join("device/name")));
        // (OpenTabletDriver's own virtual tablet is not one)
        if !name.is_empty() && !name.starts_with("OpenTabletDriver") && !known.contains(&name) {
            known.push(name);
        }
    }
    known.sort();
    let mut unknown = Vec::new();
    if known.is_empty() {
        for entry in std::fs::read_dir(sys.join("bus/usb/devices"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let dir = entry.path();
            if !MAKERS.contains(&read(&dir.join("idVendor")).as_str()) {
                continue;
            }
            let (maker, product) = (read(&dir.join("manufacturer")), read(&dir.join("product")));
            let name = if product.to_lowercase().starts_with(&maker.to_lowercase()) {
                product
            } else {
                format!("{maker} {product}").trim().to_owned()
            };
            if !name.is_empty() && !unknown.contains(&name) {
                unknown.push(name);
            }
        }
        unknown.sort();
    }
    Tablets { known, unknown }
}

/// A pen's input name without its last word: "Wacom One by Wacom M Pen"
fn pen_name(name: &str) -> String {
    let name = name.trim();
    for end in [" Pen", " pen", " Stylus", " stylus"] {
        if let Some(tablet) = name.strip_suffix(end) {
            return tablet.trim().to_owned();
        }
    }
    name.to_owned()
}

/// Whether OpenTabletDriver is installed, known before the first frame
pub(super) fn driver_installed() -> bool {
    host::file("/var/lib/flatpak/app").join(OTD).is_dir()
}

/// The first letters of the boards ROG Control Center knows: TUF and ROG
/// laptops, and the ROG Ally (aura_support.ron of asusctl)
const ROG_BOARDS: [&str; 4] = ["FA", "FX", "G", "RC7"];

/// Some(whether ROG Control Center is installed), on an ASUS laptop that it
/// knows by its maker, its kind of case and its board, or once installed
pub(super) fn asus() -> Option<bool> {
    let dmi = |name: &str| {
        std::fs::read_to_string(host::file("/sys/class/dmi/id").join(name)).unwrap_or_default()
    };
    let known = |board: &str| ROG_BOARDS.iter().any(|start| board.starts_with(start));
    let laptop = matches!(
        dmi("chassis_type").trim(),
        "8" | "9" | "10" | "11" | "14" | "30" | "31" | "32"
    );
    let installed = host::file(ROG).exists();
    (installed || laptop && dmi("sys_vendor").starts_with("ASUS") && known(&dmi("board_name")))
        .then_some(installed)
}

impl Page {
    /// Drawing tablet: the tablet plugged in, then OpenTabletDriver, then
    /// how it works
    pub(super) fn tablet<'a>(&'a self, state: &'a State) -> Element<'a, Message> {
        let tablets = &state.tablets;
        let name = tablets.name().map(str::to_owned);
        let none = || widget::space::horizontal().width(0).into();
        let open = |label: &'static str, message: Message| -> Element<'a, Message> {
            widget::button::standard(tr(label)).on_press(message).into()
        };
        let first = match (state.tablet_driver, name) {
            (true, Some(name)) => state_row(
                Standing::Good,
                name,
                tr("OpenTabletDriver runs it, in every account.").to_owned(),
                open(
                    "Open",
                    Message::Launch("flatpak", &["run", OTD], "OpenTabletDriver"),
                ),
            ),
            (true, None) => state_row(
                Standing::Plain("input-tablet-symbolic"),
                tr("No tablet plugged in").to_owned(),
                tr("OpenTabletDriver is ready: plug the tablet in.").to_owned(),
                open(
                    "Open",
                    Message::Launch("flatpak", &["run", OTD], "OpenTabletDriver"),
                ),
            ),
            (false, Some(name)) if tablets.known.is_empty() => state_row(
                Standing::Warns,
                name,
                tr("Linux’s own driver does not know this tablet. OpenTabletDriver may.")
                    .to_owned(),
                none(),
            ),
            (false, Some(name)) => state_row(
                Standing::Good,
                name,
                tr("Ready: the pen and its pressure work in drawing apps.").to_owned(),
                open("Settings", Message::OpenSettings("input")),
            ),
            (false, None) => state_row(
                Standing::Plain("input-tablet-symbolic"),
                tr("No tablet plugged in").to_owned(),
                tr("Most tablets work as soon as they are plugged in.").to_owned(),
                none(),
            ),
        };
        let unknown = !state.tablet_driver && tablets.known.is_empty() && !tablets.is_empty();
        let driver = if state.tablet_driver {
            self.button(Job::TabletDriver(false), "Remove", false)
        } else {
            self.button(Job::TabletDriver(true), "Install", unknown)
        };
        widget::column::with_capacity(2)
            .spacing(theme::spacing().space_s)
            .push(
                settings::section()
                    .add(first)
                    .add(crate::tools_details::with_command(
                        self.row(
                            "preferences-desktop-keyboard-shortcuts-symbolic",
                            "OpenTabletDriver",
                            "For its buttons, and for tablets Linux does not know.",
                            driver,
                        ),
                        Job::TabletDriver(!state.tablet_driver).terminal(),
                    )),
            )
            .push(crate::tool_steps::view(if state.tablet_driver {
                crate::tool_steps::TABLET_DRIVER
            } else {
                crate::tool_steps::TABLET
            }))
            .into()
    }

    /// What's inside's row of an ASUS laptop: the way to ROG Control Center
    pub(super) fn asus_row<'a>(&self, state: &State) -> Option<Element<'a, Message>> {
        let installed = state.asus?;
        let control = if installed {
            widget::button::standard(tr("Open"))
                .on_press(Message::Launch(
                    "rog-control-center",
                    &[],
                    "ROG Control Center",
                ))
                .into()
        } else {
            self.button(Job::Asus, "Install", false)
        };
        let row = settings::item_row(vec![
            state_icon("preferences-system-symbolic", false),
            label(
                "ROG Control Center",
                tr("Sets the fans, keyboard lighting and performance.").to_owned(),
            ),
            control,
        ])
        .spacing(theme::spacing().space_s);
        // (once installed, its Open has no command)
        let command = if installed {
            None
        } else {
            Job::Asus.terminal()
        };
        Some(crate::tools_details::with_command(row, command))
    }
}

impl Page {
    /// Whether this computer has a Bluetooth adapter
    pub fn has_bluetooth(&self) -> bool {
        self.present.bluetooth
    }

    /// A device's own action, on its row of Devices (tools_menu.rs), as on
    /// its page: Add or set up a printer, Install OpenTabletDriver for a
    /// tablet no driver took (Open once installed), the battery's switch
    pub fn row_control(&self, part: Part, suggested: bool) -> Option<Element<'_, Message>> {
        let state = self.state.as_ref()?;
        match part {
            Part::Print => Some(
                widget::button::standard(tr("Add or set up"))
                    .on_press(Message::OpenPrinters)
                    .into(),
            ),
            Part::Tablet if state.tablet_driver => Some(
                widget::button::standard(tr("Open"))
                    .on_press(Message::Launch(
                        "flatpak",
                        &["run", OTD],
                        "OpenTabletDriver",
                    ))
                    .into(),
            ),
            Part::Tablet if offers_driver(state) => {
                Some(self.button(Job::TabletDriver(true), "Install", suggested))
            }
            Part::Battery => state
                .battery_limit
                .map(|on| self.toggler(on, Job::BatteryLimit)),
            _ => None,
        }
    }

    /// Whether a device's row shows a button that asks for the password
    /// of an administrator (its padlock, common::admin_only)
    pub fn row_asks_admin(&self, part: Part) -> bool {
        part == Part::Tablet && self.state.as_ref().is_some_and(offers_driver)
    }
}

/// A tablet plugged in that no driver took, OpenTabletDriver not installed:
/// its row offers to install it
fn offers_driver(state: &State) -> bool {
    !state.tablet_driver && state.tablets.known.is_empty() && !state.tablets.is_empty()
}

/// The row: the tablet plugged in. Hidden without one, unless
/// OpenTabletDriver waits for it
pub(super) fn summary(state: &State) -> Summary {
    match (state.tablets.name(), state.tablet_driver) {
        (Some(_), false) if state.tablets.known.is_empty() => {
            Summary::Warns(tr("Not recognized: a driver may help.").to_owned())
        }
        (Some(name), _) => Summary::Says(name.to_owned()),
        (None, true) => Summary::Says(tr("No tablet plugged in").to_owned()),
        (None, false) => Summary::Hidden,
    }
}

pub const TEXTS: &[&str] = &[
    "OpenTabletDriver runs it, in every account.",
    "No tablet plugged in",
    "OpenTabletDriver is ready: plug the tablet in.",
    "Linux’s own driver does not know this tablet. OpenTabletDriver may.",
    "Ready: the pen and its pressure work in drawing apps.",
    "Most tablets work as soon as they are plugged in.",
    "For its buttons, and for tablets Linux does not know.",
    "Sets the fans, keyboard lighting and performance.",
    "Not recognized: a driver may help.",
];

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_apps::host::Host;

    #[test]
    fn pen_names() {
        assert_eq!(pen_name("Wacom One by Wacom M Pen"), "Wacom One by Wacom M");
        assert_eq!(
            pen_name("UGTABLET 10 inch PenTablet Stylus"),
            "UGTABLET 10 inch PenTablet"
        );
        assert_eq!(
            pen_name("HUION Huion Tablet_H640P"),
            "HUION Huion Tablet_H640P"
        );
    }

    /// ROG Control Center's row: the laptops it knows, not every ASUS
    #[test]
    fn rog_control_center_on_the_models_it_knows() {
        let offered = |vendor: &str, chassis: &str, board: &str| {
            let host = Host::new("asus");
            for (name, value) in [
                ("sys_vendor", vendor),
                ("chassis_type", chassis),
                ("board_name", board),
            ] {
                host.write(&format!("/sys/class/dmi/id/{name}"), &format!("{value}\n"));
            }
            asus().is_some()
        };
        let asus = "ASUSTeK COMPUTER INC.";
        for board in ["GA401IV", "G513QM", "FX505DT", "FA507RM", "RC71L"] {
            assert!(offered(asus, "10", board), "{board}");
        }
        // VivoBook, ZenBook, Chromebook, and a board that says nothing
        for board in ["X515EA", "UX425EA", "F512DA", "C433TA", ""] {
            assert!(!offered(asus, "10", board), "{board}");
        }
        // A desktop computer's board, and another maker's laptop
        assert!(!offered(asus, "3", "G10DK"));
        assert!(!offered("LENOVO", "10", "GA401IV"));
        // Already installed: its row stays, to open it
        let host = Host::new("asus-installed");
        host.write(ROG, "");
        assert_eq!(super::asus(), Some(true));
    }

    /// A pen marked as a tablet is known (its pad is not one more). A
    /// tablet maker's USB device counts only when no pen was found
    #[test]
    fn tablets_from_sysfs() {
        let root = std::env::temp_dir().join(format!("sterenn-tablets-{}", std::process::id()));
        let (sys, udev) = (root.join("sys"), root.join("udev"));
        let write = |path: &Path, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("{text}\n")).unwrap();
        };
        let usb = sys.join("bus/usb/devices/1-2");
        write(&usb.join("idVendor"), "28bd");
        write(&usb.join("manufacturer"), "XP-Pen");
        write(&usb.join("product"), "Deco 01 V3");
        write(&sys.join("bus/usb/devices/1-3/idVendor"), "046d");
        assert_eq!(
            read_in(&sys, &udev),
            Tablets {
                known: vec![],
                unknown: vec!["XP-Pen Deco 01 V3".into()]
            }
        );
        let event = |n: u32, name: &str, keys: &[&str]| {
            let dir = sys.join(format!("class/input/event{n}"));
            write(&dir.join("dev"), &format!("13:{}", 64 + n));
            write(&dir.join("device/name"), name);
            let record: Vec<String> = keys.iter().map(|key| format!("E:{key}=1")).collect();
            write(&udev.join(format!("c13:{}", 64 + n)), &record.join("\n"));
        };
        event(3, "Logitech USB Receiver", &["ID_INPUT_MOUSE"]);
        event(
            5,
            "XP-Pen Deco 01 V3 stylus",
            &["ID_INPUT", "ID_INPUT_TABLET"],
        );
        event(
            6,
            "XP-Pen Deco 01 V3 Pad",
            &["ID_INPUT_TABLET", "ID_INPUT_TABLET_PAD"],
        );
        event(7, "OpenTabletDriver Virtual Tablet", &["ID_INPUT_TABLET"]);
        assert_eq!(
            read_in(&sys, &udev),
            Tablets {
                known: vec!["XP-Pen Deco 01 V3".into()],
                unknown: vec![]
            }
        );
        assert!(read_in(&root.join("missing"), &udev).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
