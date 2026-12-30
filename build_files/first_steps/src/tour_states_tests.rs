// The computers that the tour's pages are laid out on (main_tests.rs): what
// the live session finds on each, what an installed one needs, the pictures
// and the installs under way

use super::*;
use crate::readiness::{Check, Pci};
use sterenn_apps::edition::NvidiaCard;
use sterenn_apps::host::Host;

/// An installed system: Parental controls has its row, and the NVIDIA
/// edition its button
pub fn host() -> Host {
    let host = Host::new("tour-fits");
    host.write(PARENTAL, "");
    host.write(system::UPDATES_HELPER, "");
    host
}

fn card(class: &str, vendor: &str, driver: Option<&str>, name: &str) -> Pci {
    Pci {
        class: class.to_owned(),
        vendor: vendor.to_owned(),
        driver: driver.map(str::to_owned),
        name: name.to_owned(),
    }
}

fn wifi(driver: Option<&str>) -> Pci {
    let name = "Qualcomm Atheros QCA6174 802.11ac";
    card("0x028000", "0x168c", driver, name)
}

fn disk(gb: u64, fstype: &str) -> Check {
    readiness::disk(Some(&format!(
        r#"{{"blockdevices": [{{"name":"nvme0n1","type":"disk","size":{gb}000000000,
            "rm":false,"tran":"nvme","fstype":null,"children":[{{"fstype":"{fstype}"}}]}}]}}"#
    )))
}

/// The checks of the live session
fn checks() -> Vec<(&'static str, Vec<Check>)> {
    let amd = card("0x030000", "0x1002", Some("amdgpu"), "AMD Radeon RX 9070");
    let nvidia = |driver| card("0x030000", "0x10de", driver, "NVIDIA GeForce RTX 4070");
    let sound = " 0 [PCH            ]: HDA-Intel - HDA Intel PCH";
    vec![
        (
            "ready",
            vec![
                readiness::wifi(&[wifi(Some("ath10k_pci"))], 1),
                readiness::sound(sound),
                readiness::graphics(&[amd], None),
                readiness::memory(16),
                disk(512, "ntfs"),
            ],
        ),
        (
            "one thing to look at",
            vec![
                readiness::wifi(&[], 1),
                readiness::sound(sound),
                readiness::graphics(&[nvidia(Some("nvidia"))], Some(NvidiaCard::Offered)),
                readiness::memory(16),
                disk(50, "ext4"),
            ],
        ),
        (
            "things to look at",
            vec![
                readiness::wifi(&[wifi(Some("ath10k_pci"))], 0),
                readiness::sound(""),
                readiness::graphics(&[nvidia(Some("nouveau"))], Some(NvidiaCard::Offered)),
                readiness::memory(6),
                disk(1000, "BitLocker"),
            ],
        ),
        (
            "problems",
            vec![
                readiness::wifi(&[wifi(None)], 0),
                readiness::sound(""),
                readiness::graphics(&[nvidia(None)], Some(NvidiaCard::Offered)),
                readiness::memory(2),
                readiness::disk(Some(r#"{"blockdevices": []}"#)),
            ],
        ),
        (
            "not read",
            vec![
                readiness::wifi(&[], 0),
                readiness::sound(""),
                readiness::graphics(&[], None),
                readiness::memory(0),
                readiness::disk(None),
            ],
        ),
    ]
}

/// What an installed computer needs, on the last page
fn needs() -> Vec<(&'static str, Computer, Nvidia)> {
    let known = Computer {
        online: Some(true),
        nvidia: None,
        driver_key: true,
        firmware: Some(Vec::new()),
        battery_limit: None,
        battery: None,
    };
    let nvidia = Computer {
        nvidia: Some(NvidiaCard::Offered),
        ..known.clone()
    };
    let everything = Computer {
        online: Some(false),
        firmware: Some(vec!["UEFI dbx".to_owned(), "Thunderbolt Dock".to_owned()]),
        battery_limit: Some(false),
        ..nvidia.clone()
    };
    let one = |change: fn(&mut Computer)| {
        let mut computer = known.clone();
        change(&mut computer);
        computer
    };
    vec![
        ("nothing", known.clone(), Nvidia::Idle),
        (
            "offline",
            one(|computer| computer.online = Some(false)),
            Nvidia::Idle,
        ),
        (
            "firmware",
            one(|computer| computer.firmware = Some(vec!["UEFI dbx".to_owned()])),
            Nvidia::Idle,
        ),
        (
            "a battery",
            one(|computer| computer.battery_limit = Some(true)),
            Nvidia::Idle,
        ),
        ("an NVIDIA card", nvidia.clone(), Nvidia::Idle),
        (
            "an NVIDIA card, on its way",
            nvidia.clone(),
            Nvidia::Switching,
        ),
        (
            "an NVIDIA card, at the next restart",
            nvidia.clone(),
            Nvidia::Switched,
        ),
        (
            "an NVIDIA card, its driver ready",
            Computer {
                nvidia: Some(NvidiaCard::Ready),
                driver_key: false,
                ..nvidia
            },
            Nvidia::Idle,
        ),
        ("everything", everything, Nvidia::Idle),
    ]
}

/// What does not fit in the page `what`. What a computer has, and what to do
/// about it, takes the lines it needs, and a computer that needs everything
/// makes the page scroll
pub fn wrong<T: Tour>(tour: &App<T>, what: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    fits_check::look_first(&mut wrong, tour, TOUR_SIZE, what);
    if what.starts_with(READY) || what.starts_with(CHECKS) {
        wrong.retain(|line| !line.contains(" lines ("));
    }
    if what.ends_with(LISTED) {
        wrong.retain(|line| !line.contains(" scrolls by "));
    }
    wrong
}

const READY: &str = "Ready";
const CHECKS: &str = "The checks";
const LISTED: &str = ", listed";

/// The live session's pages once the computer is checked
pub fn live(live: &mut App<LiveTour>, mut look: impl FnMut(&App<LiveTour>, String)) {
    for (what, checks) in checks() {
        live.readiness = Some(checks);
        for at in 0..live.pages.len() {
            let page = match live.pages[at].body {
                Body::Readiness => CHECKS,
                Body::Install => "The install",
                _ => continue,
            };
            live.page_i = at;
            look(live, format!("{page}, {what}"));
        }
    }
}

/// The tour's pages with the pictures of the system, then while apps
/// install, then its last page on several computers
pub fn first_steps(
    tour: &mut App<FirstStepsTour>,
    mut look: impl FnMut(&App<FirstStepsTour>, String),
) {
    pictures(tour);
    tour.preinstall = vec!["org.mozilla.firefox".to_owned(); 9];
    tour.preinstall_running = true;
    tour.install = Install::Running {
        apps: vec!["org.videolan.VLC".to_owned(); 12],
        tools: Vec::new(),
        pending: 1,
        failed: None,
    };
    tour.look_changed = true;
    for at in 0..tour.pages.len() {
        tour.page_i = at;
        look(
            tour,
            if matches!(tour.pages[at].body, Body::Ready) {
                format!("{READY}, installing")
            } else {
                format!("Installing, page {}", at + 1)
            },
        );
    }
    tour.install = Install::Done;
    tour.preinstall_running = false;
    for (what, computer, nvidia) in needs() {
        tour.computer = Some(computer);
        tour.nvidia = nvidia;
        if what == "an NVIDIA card" {
            let last = tour.page_i;
            tour.page_i = (tour.pages.iter())
                .position(|page| matches!(page.body, Body::Profiles))
                .expect("the page of the apps");
            tour.sub = Some(sterenn_apps::apps::GAMES);
            look(tour, format!("Games, {what}"));
            tour.sub = None;
            tour.page_i = last;
        }
        for shown in [false, true] {
            tour.computer_shown = shown;
            // (listed one by one: only where there are several)
            if shown && what != "everything" {
                continue;
            }
            let how = if shown { LISTED } else { "" };
            look(tour, format!("{READY}, {what}{how}"));
        }
    }
}

/// The pictures and wallpapers of the system
fn pictures(tour: &mut App<FirstStepsTour>) {
    let paths: Vec<PathBuf> = (0..22).map(|n| format!("{n}.png").into()).collect();
    tour.avatars = style::waiting_pictures(&paths);
    let empty = widget::image::Handle::from_rgba(1, 1, vec![0; 4]);
    tour.wallpapers = std::iter::once("sterenn-45-polaris.jpg".to_owned())
        .chain((0..8).map(|n| format!("{n}.jpg")))
        .map(|name| (name.into(), empty.clone()))
        .collect();
}
