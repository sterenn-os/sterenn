// Which Sterenn OS image runs, and whether it suits the computer's graphics
// card: shared by the tour (system.rs) and Tools (more.rs)

use crate::host;
use crate::os_release;
use std::path::Path;
use std::process::Stdio;

const IMAGE_INFO: &str = "/usr/share/ublue-os/image-info.json";
/// The PCI device id of the oldest graphics card that NVIDIA's driver
/// supports. 99-tests.sh compares it with NVIDIA's own list
const OLDEST_NVIDIA: &str =
    include_str!("../../../system_files/usr/share/sterenn/nvidia-oldest-card");

/// The version of Sterenn OS that runs ("45.20261128.1", IMAGE_VERSION of
/// os-release), None when unknown
pub fn image_version() -> Option<String> {
    os_release("IMAGE_VERSION")
}

/// The name of the Sterenn OS release that runs ("Polaris": one per Fedora
/// release, build_files/release-names), from VERSION_CODENAME of
/// os-release ("polaris"). None when unknown
pub fn release_name() -> Option<String> {
    os_release("VERSION_CODENAME").and_then(|codename| release_name_of(&codename))
}

/// The last day the version that runs gets fixes ("2027-12-09",
/// SUPPORT_END of os-release), None when unknown
pub fn support_end() -> Option<String> {
    os_release("SUPPORT_END")
}

/// "polaris" -> "Polaris"
fn release_name_of(codename: &str) -> Option<String> {
    let mut chars = codename.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// A value of /usr/lib/os-release (or of the file STERENN_OS_RELEASE names,
/// for the image build's screenshots), None when missing or empty
fn os_release(key: &str) -> Option<String> {
    let path = std::env::var_os("STERENN_OS_RELEASE").map_or_else(
        || host::file("/usr/lib/os-release"),
        std::path::PathBuf::from,
    );
    os_release::value(&std::fs::read_to_string(path).ok()?, key)
}

/// "sterenn" or "sterenn-nvidia", the image names (empty when unknown)
pub fn image_name() -> String {
    std::fs::read_to_string(host::file(IMAGE_INFO))
        .ok()
        .and_then(|info| name_in(&info))
        .unwrap_or_default()
}

/// The image name in the image's own description (image-info.json)
fn name_in(info: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(info)
        .ok()?
        .get("image-name")?
        .as_str()
        .map(str::to_owned)
}

/// The computer's NVIDIA graphics card, by the driver that suits it
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NvidiaCard {
    /// NVIDIA's driver no longer supports it: the open driver is the right
    /// one, in either edition
    Older,
    /// The standard edition runs, the NVIDIA edition has its driver
    Offered,
    /// The same, and the NVIDIA edition waits for the next restart
    Ready,
    /// The NVIDIA edition runs, which has its driver
    InUse,
}

/// The NVIDIA graphics card, None without one
pub fn nvidia() -> Option<NvidiaCard> {
    let supported = nvidia_cards(&host::file("/sys/bus/pci/devices"))
        .into_iter()
        .map(|device| nvidia_supports(&device))
        .max()?;
    Some(match supported {
        false => NvidiaCard::Older,
        true if image_name().ends_with("-nvidia") => NvidiaCard::InUse,
        true => NvidiaCard::Offered,
    })
}

/// The same, and whether the NVIDIA edition is there for the next restart
/// (asks rpm-ostree once an update waits: off the window's thread)
pub fn nvidia_and_next() -> Option<NvidiaCard> {
    match nvidia()? {
        NvidiaCard::Offered if nvidia_is_next() => Some(NvidiaCard::Ready),
        card => Some(card),
    }
}

fn nvidia_is_next() -> bool {
    host::file("/run/ostree/staged-deployment").exists()
        && host::program("rpm-ostree")
            .args(["status", "--json"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .and_then(|output| serde_json::from_slice(&output.stdout).ok())
            .is_some_and(|status: serde_json::Value| {
                let deployments = status["deployments"].as_array();
                deployments.into_iter().flatten().any(|next| {
                    let image = next["container-image-reference"].as_str();
                    next["staged"] == true && image.is_some_and(|image| image.contains("-nvidia:"))
                })
            })
}

/// Whether NVIDIA's driver supports the graphics card with this PCI device
/// id ("0x2786")
fn nvidia_supports(device: &str) -> bool {
    let number = |id: &str| u16::from_str_radix(id.trim().strip_prefix("0x")?, 16).ok();
    matches!((number(OLDEST_NVIDIA), number(device)),
        (Some(oldest), Some(device)) if device >= oldest)
}

/// The device ids of the NVIDIA graphics cards among the computer's devices
/// (the folders of /sys/bus/pci/devices)
fn nvidia_cards(devices: &Path) -> Vec<String> {
    let read = |dir: &Path, name: &str| {
        std::fs::read_to_string(dir.join(name))
            .map(|value| value.trim().to_owned())
            .unwrap_or_default()
    };
    std::fs::read_dir(devices)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        // Class 0x03xxxx: display controller (VGA, 3D)
        .filter(|dir| read(dir, "vendor") == "0x10de" && read(dir, "class").starts_with("0x03"))
        .map(|dir| read(&dir, "device"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_release_from_os_release() {
        let text = "NAME=\"Sterenn OS\"\nVERSION=\"Polaris (F45.20261130.1)\"\n\
                    VERSION_ID=45\nVERSION_CODENAME=polaris\nIMAGE_VERSION=\"45.20261130.1\"\n";
        assert_eq!(
            os_release::value(text, "IMAGE_VERSION").as_deref(),
            Some("45.20261130.1")
        );
        assert_eq!(
            os_release::value(text, "VERSION").as_deref(),
            Some("Polaris (F45.20261130.1)")
        );
        assert_eq!(
            os_release::value(text, "VERSION_CODENAME").as_deref(),
            Some("polaris")
        );
        assert_eq!(os_release::value(text, "VARIANT_ID"), None);
        assert_eq!(
            os_release::value("VERSION_CODENAME=\n", "VERSION_CODENAME"),
            None
        );
        assert_eq!(release_name_of("polaris").as_deref(), Some("Polaris"));
        assert_eq!(release_name_of(""), None);
    }

    #[test]
    fn reads_the_image_name() {
        let info = r#"{"image-name": "sterenn-nvidia", "image-vendor": "sterenn-os", "fedora-version": "45"}"#;
        assert_eq!(name_in(info).as_deref(), Some("sterenn-nvidia"));
        assert_eq!(name_in(r#"{"image-name": 3}"#), None);
        assert_eq!(name_in("{}"), None);
        assert_eq!(name_in("not JSON"), None);
    }

    /// The driver is offered until the NVIDIA edition waits for the restart,
    /// not any other version
    #[test]
    fn the_nvidia_edition_waits_for_the_restart() {
        let host = host::Host::new("edition-next");
        let card = "/sys/bus/pci/devices/0000:01:00.0";
        for (file, value) in [
            ("vendor", "0x10de"),
            ("class", "0x030000"),
            ("device", "0x2786"),
        ] {
            host.write(&format!("{card}/{file}"), value);
        }
        assert_eq!(nvidia_and_next(), Some(NvidiaCard::Offered));
        assert!(host.calls().is_empty(), "{:?}", host.calls());
        host.write("/run/ostree/staged-deployment", "");
        for (image, staged, card) in [
            ("sterenn-nvidia", true, NvidiaCard::Ready),
            ("sterenn-nvidia", false, NvidiaCard::Offered),
            ("sterenn", true, NvidiaCard::Offered),
        ] {
            let image = format!("ostree-image-signed:docker://ghcr.io/sterenn-os/{image}:stable");
            let status = serde_json::json!({"deployments": [
                {"container-image-reference": image, "staged": staged}]});
            host.program("rpm-ostree", &format!("echo '{status}'"));
            assert_eq!(nvidia_and_next(), Some(card), "{image}, {staged}");
        }
        host.program("rpm-ostree", "exit 1");
        assert_eq!(nvidia_and_next(), Some(NvidiaCard::Offered));
    }

    /// Only a graphics card counts: not the sound of an NVIDIA card (its
    /// HDMI output), not another maker's card
    #[test]
    fn finds_the_nvidia_graphics_cards() {
        let base = std::env::temp_dir().join(format!("sterenn-edition-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let device = |computer: &str, address: &str, vendor: &str, class: &str, device: &str| {
            let dir = base.join(computer).join(address);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("vendor"), format!("{vendor}\n")).unwrap();
            std::fs::write(dir.join("class"), format!("{class}\n")).unwrap();
            std::fs::write(dir.join("device"), format!("{device}\n")).unwrap();
        };
        let cards = |computer: &str| nvidia_cards(&base.join(computer));
        device("desktop", "0000:00:1f.3", "0x8086", "0x040300", "0x7a50");
        device("desktop", "0000:01:00.0", "0x10de", "0x030000", "0x2786");
        device("desktop", "0000:01:00.1", "0x10de", "0x040300", "0x22bc");
        assert_eq!(cards("desktop"), ["0x2786"]);
        // A laptop with two cards: the NVIDIA one is a "3D controller"
        device("laptop", "0000:00:02.0", "0x8086", "0x030000", "0x3e9b");
        device("laptop", "0000:01:00.0", "0x10de", "0x030200", "0x1c8d");
        assert_eq!(cards("laptop"), ["0x1c8d"]);
        device("intel", "0000:00:02.0", "0x8086", "0x030000", "0x3e9b");
        assert!(cards("intel").is_empty());
        device("amd", "0000:03:00.0", "0x1002", "0x030000", "0x744c");
        // An NVIDIA network or sound device alone
        device("amd", "0000:04:00.0", "0x10de", "0x040300", "0x22bc");
        assert!(cards("amd").is_empty());
        assert!(cards("no such folder").is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn nvidia_supports_the_oldest_card_and_newer_ones() {
        // Titan RTX, GeForce GTX 1650, RTX 4070, and one of the years to come
        for device in ["0x1e02", "0x1f82", "0x2786\n", "0xffff"] {
            assert!(nvidia_supports(device), "{device}");
        }
        // GeForce 210, GTX 1080, Titan V, then what cannot be read
        for device in ["0x0a65", "0x1b80", "0x1d81", "0x1e01", "", "2786", "0x"] {
            assert!(!nvidia_supports(device), "{device}");
        }
    }
}
