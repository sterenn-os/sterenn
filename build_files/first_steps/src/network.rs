// Whether the computer reaches the internet, as NetworkManager sees it:
// shared by the tour (system.rs) and the error cards (failure.rs), and
// whether its connection has a data limit (updates_status.rs)

use std::process::Stdio;

/// Some(true) with full internet access. Some(false) without, and also on a
/// network that does not reach the internet ("limited") or that asks to log
/// in first (a captive portal: "portal", hotel or station Wi-Fi). None when
/// unknown
pub fn online() -> Option<bool> {
    let output = crate::host::program("nmcli")
        .args(["networking", "connectivity"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    connectivity(&String::from_utf8_lossy(&output.stdout))
}

/// `nmcli networking connectivity`'s answer, read as online()
fn connectivity(answer: &str) -> Option<bool> {
    match answer.trim() {
        "full" => Some(true),
        "none" | "limited" | "portal" => Some(false),
        _ => None,
    }
}

/// Whether NetworkManager says, or guesses, that the connection has a data
/// limit, such as a phone's: the automatic updates wait for another one
pub fn metered() -> bool {
    let output = crate::host::program("busctl")
        .args(["get-property", "org.freedesktop.NetworkManager"])
        .arg("/org/freedesktop/NetworkManager")
        .args(["org.freedesktop.NetworkManager", "Metered"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    // NMMetered: 1 yes, 3 guess-yes
    output.is_ok_and(|output| matches!(output.stdout.trim_ascii(), b"u 1" | b"u 3"))
}

#[cfg(test)]
mod tests {
    use super::connectivity;

    #[test]
    fn a_connection_with_a_data_limit() {
        let host = crate::host::Host::new("network-metered");
        assert!(!super::metered());
        for (answer, metered) in [
            ("u 0", false),
            ("u 1", true),
            ("u 2", false),
            ("u 3", true),
            ("u 4", false),
        ] {
            host.program("busctl", &format!("echo {answer}"));
            assert_eq!(super::metered(), metered, "{answer}");
        }
    }

    #[test]
    fn connectivity_answers() {
        assert_eq!(connectivity("full\n"), Some(true));
        for answer in ["none", "limited", "portal\n"] {
            assert_eq!(connectivity(answer), Some(false), "{answer}");
        }
        assert_eq!(connectivity("unknown"), None);
        assert_eq!(connectivity(""), None);
        let host = crate::host::Host::new("network-online");
        assert_eq!(super::online(), None);
        host.program("nmcli", "echo portal");
        assert_eq!(super::online(), Some(false));
        host.program("nmcli", "echo full");
        assert_eq!(super::online(), Some(true));
        assert_eq!(host.calls(), ["nmcli networking connectivity"; 2]);
    }
}
