// The live ISO's trial session: how the apps know they run in it, and how
// much room is left for apps installed there. Its root is a snapshot kept
// in memory: what is written to it takes memory, and a snapshot that fills
// up breaks the session.

use std::process::Stdio;
use std::sync::OnceLock;

/// What the kernel's command line has in the live ISO only (dracut's
/// dmsquash-live)
const LIVE_ARGUMENT: &str = "rd.live.image";

/// Room kept free after an app installed in the trial session
pub const ROOM_MARGIN: u64 = 1 << 30;

/// Whether this is the live ISO's trial session (read once)
pub fn session() -> bool {
    static LIVE: OnceLock<bool> = OnceLock::new();
    *LIVE.get_or_init(|| {
        std::fs::read_to_string("/proc/cmdline").is_ok_and(|cmdline| on_cmdline(&cmdline))
    })
}

fn on_cmdline(cmdline: &str) -> bool {
    cmdline.split_whitespace().any(|argument| {
        argument == LIVE_ARGUMENT || argument.strip_prefix(LIVE_ARGUMENT) == Some("=1")
    })
}

/// The room left for apps in the trial session, in bytes: the least of the
/// root's free space, the free space of /run (the memory that holds the
/// snapshot's changes) and the memory still available
pub fn room() -> Option<u64> {
    let output = std::process::Command::new("df")
        .args(["--output=avail", "-B1", "/", "/run"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let disks = free_spaces(&String::from_utf8_lossy(&output.stdout));
    let memory = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|meminfo| available_memory(&meminfo));
    disks.into_iter().chain(memory).min()
}

/// The figures of `df --output=avail -B1`, under its heading
fn free_spaces(df: &str) -> Vec<u64> {
    df.lines()
        .skip(1)
        .filter_map(|line| line.trim().parse().ok())
        .collect()
}

/// MemAvailable of /proc/meminfo, in bytes
fn available_memory(meminfo: &str) -> Option<u64> {
    let line = meminfo
        .lines()
        .find_map(|line| line.strip_prefix("MemAvailable:"))?;
    let kib: u64 = line.trim().strip_suffix("kB")?.trim().parse().ok()?;
    Some(kib * 1024)
}

/// A size as flatpak prints it in the C locale ("491.5 MB", "12.3 kB",
/// "512 bytes": powers of 1000), in bytes
pub fn parse_size(size: &str) -> Option<u64> {
    let (number, unit) = size.trim().split_once(' ')?;
    let number: f64 = number.parse().ok()?;
    let factor = match unit.trim() {
        "byte" | "bytes" => 1.0,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        "TB" => 1e12,
        _ => return None,
    };
    // (sizes are positive and far under u64's limit)
    Some((number * factor).round() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_from_the_kernel_command_line() {
        let live =
            "BOOT_IMAGE=/images/pxeboot/vmlinuz root=live:CDLABEL=Sterenn rd.live.image quiet";
        assert!(on_cmdline(live));
        assert!(on_cmdline("root=live:LABEL=x rd.live.image=1"));
        assert!(!on_cmdline(
            "BOOT_IMAGE=(hd0,gpt2)/boot/ostree/vmlinuz ostree=/ostree/boot.1 rw quiet"
        ));
        // (another argument that starts the same way)
        assert!(!on_cmdline("rd.live.image.overlay=x"));
    }

    #[test]
    fn room_is_read_from_df_and_meminfo() {
        assert_eq!(
            free_spaces(" Avail\n7812345600\n 3912000000\n"),
            vec![7_812_345_600, 3_912_000_000]
        );
        assert_eq!(free_spaces("Avail\n"), Vec::<u64>::new());
        let meminfo = "MemTotal:       16303128 kB\nMemFree:         9054380 kB\nMemAvailable:   12345678 kB\n";
        assert_eq!(available_memory(meminfo), Some(12_345_678 * 1024));
        assert_eq!(available_memory("MemTotal: 1 kB\n"), None);
    }

    #[test]
    fn sizes_as_flatpak_prints_them() {
        assert_eq!(parse_size("491.5 MB"), Some(491_500_000));
        assert_eq!(parse_size("1.2 GB"), Some(1_200_000_000));
        assert_eq!(parse_size("12.3 kB"), Some(12_300));
        assert_eq!(parse_size("512 bytes"), Some(512));
        assert_eq!(parse_size("1 byte"), Some(1));
        assert_eq!(parse_size("unknown"), None);
        assert_eq!(parse_size("3 MiB"), None);
    }
}
