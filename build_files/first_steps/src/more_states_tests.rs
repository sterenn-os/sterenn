// The computers whose tools' pages are laid out (tools_fits_tests.rs): what
// is plugged in, installed and chosen on each

use super::state::Printer;
use super::*;
use crate::disks::{Disk, Status};
use crate::tool_list::Tool;

/// A laptop with nothing added yet
pub fn new() -> State {
    State {
        name: "sterenn".to_owned(),
        scanner: true,
        localsend: true,
        efi: true,
        dark: true,
        bars_visible: true,
        installed: vec![BTreeSet::new(); CATEGORIES.len()],
        brew: true,
        storage: Some(crate::maintenance::Disk {
            total: 512_000_000_000,
            used: 298_000_000_000,
            free: 214_000_000_000,
        }),
        version: Some("45.20261227.2".to_owned()),
        release: Some("Polaris".to_owned()),
        ..State::default()
    }
}

/// The printers, the default one first
fn printers(names: &[&str]) -> Vec<Printer> {
    names
        .iter()
        .enumerate()
        .map(|(n, name)| Printer {
            name: (*name).to_owned(),
            default: n == 0,
        })
        .collect()
}

fn tablets(known: &[&str], unknown: &[&str]) -> devices::Tablets {
    let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
    devices::Tablets {
        known: names(known),
        unknown: names(unknown),
    }
}

/// A disk of 2 TB
fn disk(name: &str, fstype: &str, status: Status) -> Disk {
    Disk {
        uuid: name.to_owned(),
        name: name.to_owned(),
        size: 2_000_000_000_000,
        ssd: fstype == "ntfs",
        fstype: fstype.to_owned(),
        status,
    }
}

/// Disks to open at startup, which did not open this time when that `fails`
fn opened(fails: bool) -> Vec<Disk> {
    let on = |path: &str, open| Status::On {
        path: path.to_owned(),
        open,
    };
    vec![
        disk("Photos", "ntfs", on("/var/mnt/Photos", !fails)),
        disk("Games", "ext4", on("/var/mnt/Games", !fails)),
        disk("Films", "exfat", Status::Off),
    ]
}

/// The tools whose page changes with the computer, on each other than new():
/// the device plugged in, the app installed, the choice made
pub fn pages() -> Vec<(Tool, &'static str, State)> {
    let with = |change: &dyn Fn(&mut State)| {
        let mut state = new();
        change(&mut state);
        state
    };
    let wacom = ["Wacom Intuos BT M"];
    let huion = ["HUION Kamvas Pro 13"];
    let print = [
        ("none, no scanner", with(&|state| state.scanner = false)),
        (
            "one",
            with(&|state| state.printers = printers(&["Brother HL-L2350DW"])),
        ),
        (
            "two",
            with(&|state| state.printers = printers(&["Brother HL-L2350DW", "HP LaserJet M110w"])),
        ),
    ];
    let tablet = [
        ("known", with(&|state| state.tablets = tablets(&wacom, &[]))),
        (
            "not known",
            with(&|state| state.tablets = tablets(&[], &huion)),
        ),
        (
            "its driver, none",
            with(&|state| state.tablet_driver = true),
        ),
        (
            "its driver",
            with(&|state| {
                state.tablet_driver = true;
                state.tablets = tablets(&huion, &[]);
            }),
        ),
    ];
    let inside = [
        (
            "an NVIDIA card",
            with(&|state| state.nvidia = Some(NvidiaCard::InUse)),
        ),
        ("an ASUS laptop", with(&|state| state.asus = Some(false))),
        (
            "an ASUS laptop, its app installed",
            with(&|state| state.asus = Some(true)),
        ),
        (
            "not read",
            with(&|state| {
                state.storage = None;
                state.version = None;
                state.release = None;
            }),
        ),
    ];
    let battery = [
        ("no limit", with(&|state| state.battery_limit = Some(false))),
        ("limited", with(&|state| state.battery_limit = Some(true))),
    ];
    let disks = [
        ("open", with(&|state| state.disks = opened(false))),
        ("not open", with(&|state| state.disks = opened(true))),
        (
            "not offered",
            with(&|state| {
                state.disks = vec![
                    disk("Windows", "ntfs", Status::Windows),
                    disk("Work", "", Status::Encrypted { bitlocker: true }),
                    disk("Archive", "", Status::Encrypted { bitlocker: false }),
                    disk("Music", "btrfs", Status::ByHand),
                    disk("Camera", "vfat", Status::Off),
                    disk("Old PC", "ntfs", Status::Off),
                ];
            }),
        ),
    ];
    let look = [
        ("a big screen", with(&|state| state.display = Some(false))),
        (
            "a bar at the bottom",
            with(&|state| {
                state.display = Some(true);
                state.bottom_bar = true;
                state.dark = false;
            }),
        ),
    ];
    let key = |key| {
        with(&|state| {
            state.nvidia = Some(NvidiaCard::InUse);
            state.driver_key = key;
        })
    };
    let nvidia = [
        (
            "the open driver",
            with(&|state| state.nvidia = Some(NvidiaCard::Offered)),
        ),
        (
            "an older card",
            with(&|state| state.nvidia = Some(NvidiaCard::Older)),
        ),
        (
            "ready for the restart",
            with(&|state| {
                state.nvidia = Some(NvidiaCard::Ready);
                state.driver_key = Some(DriverKey::Queued);
            }),
        ),
        (
            "ready, no key to allow",
            with(&|state| state.nvidia = Some(NvidiaCard::Ready)),
        ),
        ("in use", key(None)),
        ("waits", key(Some(DriverKey::Missing))),
        ("at the next restart", key(Some(DriverKey::Queued))),
    ];
    let fonts = [("installed", with(&|state| state.fonts = true))];
    let apps = [(
        "some installed",
        with(&|state| {
            state.fonts = true;
            for installed in &mut state.installed {
                installed.insert(0);
            }
        }),
    )];
    let transfer = [("no LocalSend", with(&|state| state.localsend = false))];
    let advanced = [
        ("UEFI", with(&|state| state.vms = true)),
        (
            "legacy BIOS",
            with(&|state| {
                state.efi = false;
                state.flatpark = true;
            }),
        ),
    ];
    let mut pages = Vec::new();
    let mut add = |tool, states: Vec<(&'static str, State)>| {
        pages.extend(states.into_iter().map(|(what, state)| (tool, what, state)));
    };
    add(Tool::Print, print.into());
    add(Tool::Tablet, tablet.into());
    add(Tool::Inside, inside.into());
    add(Tool::Battery, battery.into());
    add(Tool::Disks, disks.into());
    add(Tool::Look, look.into());
    add(Tool::Nvidia, nvidia.into());
    add(Tool::Fonts, fonts.into());
    add(Tool::Apps, apps.into());
    add(Tool::Transfer, transfer.into());
    add(Tool::Advanced, advanced.into());
    pages
}
