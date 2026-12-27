// Which Sterenn OS image runs, and whether it suits the computer's graphics
// card: shared by the tour (system.rs) and Tools (more.rs)

use crate::host;
use std::path::Path;

const IMAGE_INFO: &str = "/usr/share/ublue-os/image-info.json";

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
    value_of(&std::fs::read_to_string(path).ok()?, key)
}

fn value_of(os_release: &str, key: &str) -> Option<String> {
    os_release
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        .map(|value| value.trim_matches('"').to_owned())
        .filter(|value| !value.is_empty())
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

/// An NVIDIA graphics card: Some(whether the NVIDIA edition runs). None
/// without one
pub fn nvidia() -> Option<bool> {
    nvidia_card(&host::file("/sys/bus/pci/devices")).then(|| image_name().ends_with("-nvidia"))
}

/// Whether one of the computer's devices (the folders of /sys/bus/pci/
/// devices) is an NVIDIA graphics card
fn nvidia_card(devices: &Path) -> bool {
    let read = |dir: &Path, name: &str| {
        std::fs::read_to_string(dir.join(name))
            .map(|value| value.trim().to_owned())
            .unwrap_or_default()
    };
    std::fs::read_dir(devices)
        .into_iter()
        .flatten()
        .flatten()
        .any(|entry| {
            let dir = entry.path();
            // Class 0x03xxxx: display controller (VGA, 3D)
            read(&dir, "vendor") == "0x10de" && read(&dir, "class").starts_with("0x03")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_release_from_os_release() {
        let text = "NAME=\"Sterenn OS\"\nVERSION=\"Polaris (F45.20261130.1)\"\n\
                    VERSION_ID=45\nVERSION_CODENAME=polaris\nIMAGE_VERSION=\"45.20261130.1\"\n";
        assert_eq!(
            value_of(text, "IMAGE_VERSION").as_deref(),
            Some("45.20261130.1")
        );
        assert_eq!(
            value_of(text, "VERSION").as_deref(),
            Some("Polaris (F45.20261130.1)")
        );
        assert_eq!(
            value_of(text, "VERSION_CODENAME").as_deref(),
            Some("polaris")
        );
        assert_eq!(value_of(text, "VARIANT_ID"), None);
        assert_eq!(value_of("VERSION_CODENAME=\n", "VERSION_CODENAME"), None);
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

    /// Only a graphics card counts: not the sound of an NVIDIA card (its
    /// HDMI output), not another maker's card
    #[test]
    fn finds_an_nvidia_graphics_card() {
        let base = std::env::temp_dir().join(format!("sterenn-edition-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let device = |computer: &str, address: &str, vendor: &str, class: &str| {
            let dir = base.join(computer).join(address);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("vendor"), format!("{vendor}\n")).unwrap();
            std::fs::write(dir.join("class"), format!("{class}\n")).unwrap();
        };
        device("desktop", "0000:00:1f.3", "0x8086", "0x040300");
        device("desktop", "0000:01:00.0", "0x10de", "0x030000");
        device("desktop", "0000:01:00.1", "0x10de", "0x040300");
        assert!(nvidia_card(&base.join("desktop")));
        // A laptop with two cards: the NVIDIA one is a "3D controller"
        device("laptop", "0000:00:02.0", "0x8086", "0x030000");
        device("laptop", "0000:01:00.0", "0x10de", "0x030200");
        assert!(nvidia_card(&base.join("laptop")));
        device("intel", "0000:00:02.0", "0x8086", "0x030000");
        assert!(!nvidia_card(&base.join("intel")));
        device("amd", "0000:03:00.0", "0x1002", "0x030000");
        // An NVIDIA network or sound device alone
        device("amd", "0000:04:00.0", "0x10de", "0x040300");
        assert!(!nvidia_card(&base.join("amd")));
        assert!(!nvidia_card(&base.join("no such folder")));
        let _ = std::fs::remove_dir_all(&base);
    }
}
