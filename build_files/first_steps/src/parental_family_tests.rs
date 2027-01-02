// The family of the parental service's tests: Marie, a parent, and her
// children Léa and Tom, on a stand-in for the system (host.rs).

use super::*;
use sterenn_core::host::Host;

/// The user id the tests run as: Léa's, so that the processes and files
/// the tests make are hers
pub(crate) fn me() -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata("/proc/self").map_or(0, |meta| meta.uid())
}

/// 2026-12-17, a Thursday, 16:00
pub(crate) const NOW: &str = "2026-12-17 16 00 4 1797523200";

pub(crate) fn now() -> Now {
    Now::parse(NOW).unwrap()
}

/// The words of the notifications a child got, once there are as many
pub(crate) fn told(host: &Host, count: usize) -> Vec<String> {
    let told = || -> Vec<String> {
        std::fs::read_to_string(host.path("/told"))
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    sterenn_core::host::wait_for("the notifications", || told().len() >= count);
    told()
}

/// A computer with a parent, Marie (1000, an administrator), and two
/// children with the rules a new child gets, Léa (the tests' own user id)
/// and Tom (1003), neither logged in. Léa is in the children's group, and
/// so is Max, a child no more.
pub(crate) fn family(name: &str) -> Host {
    let host = Host::new(name);
    let me = me();
    host.program(
        "id",
        &format!(
            "case \"$2\" in marie) echo 1000;; lea) echo {me};; tom) echo 1003;; *) exit 1;; esac"
        ),
    );
    host.program(
        "getent",
        &format!(
            r#"case "$1 $2" in
  "group wheel") echo "wheel:x:10:marie";;
  "group sterenn-children") echo "sterenn-children:x:980:lea,max";;
  "passwd marie") echo "marie:x:1000:1000::/home/marie:/bin/bash";;
  "passwd lea") echo "lea:x:{me}:{me}:Léa Martin,,,:/home/lea:/bin/bash";;
  "passwd tom") echo "tom:x:1003:1003::/home/tom:/bin/bash";;
  *) exit 2;;
esac"#
        ),
    );
    host.program("date", &format!("echo '{NOW}'"));
    host.program(
        "loginctl",
        r#"case "$1" in
  show-user) cat "$ROOT/sessions/$2" 2>/dev/null;;
  show-session) cat "$ROOT/sessions/session-$2" 2>/dev/null;;
esac
exit 0"#,
    );
    for program in ["timedatectl", "setfacl", "gpasswd", "systemctl", "chcon"] {
        host.program(program, "exit 0");
    }
    // (starts the notifications, whose words are on its standard input)
    host.program(
        "timeout",
        r#"printf '%s\n' "$(tr '\n' ' ')" >> "$ROOT/told""#,
    );
    host.program(
        "nft",
        r#"[ "$1" = "-f" ] && cat > "$ROOT/nft-rules"
[ "$1" = "list" ] && [ ! -e "$ROOT/nft-rules" ] && exit 1
exit 0"#,
    );
    for user in ["lea", "tom"] {
        set_rules(&host, user, &Rules::default());
    }
    std::fs::create_dir_all(host.path("/home/lea")).unwrap();
    host
}

pub(crate) fn set_rules(host: &Host, user: &str, rules: &Rules) {
    host.write(
        &format!("/var/lib/sterenn/parental-rules/{user}.json"),
        &rules.to_json(),
    );
}

/// Léa alone has rules, and the system is as the service leaves it: she is in
/// the children's group, and the files of the accounts (their answers are kept
/// while these do not change) and Firefox's settings are in place
pub(crate) fn settled(host: &Host) {
    let me = me();
    host.write("/etc/passwd", "");
    host.write("/etc/group", "");
    std::fs::remove_file(host.path("/var/lib/sterenn/parental-rules/tom.json")).unwrap();
    host.program("id", &format!("echo {me}"));
    host.program(
        "getent",
        &format!(
            r#"case "$1 $2" in
  "group root") echo "root:x:0:";;
  "group wheel") echo "wheel:x:10:marie";;
  "group sterenn-children") echo "sterenn-children:x:980:lea";;
  "passwd lea") echo "lea:x:{me}:{me}::/home/lea:/bin/bash";;
  *) exit 2;;
esac"#
        ),
    );
    host.write(
        "/usr/share/sterenn/firefox/policies/policies.json",
        r#"{"policies": {}}"#,
    );
}

/// The time a child used today
pub(crate) fn set_used(host: &Host, user: &str, seconds: u64) {
    let mut usage = Usage::default();
    usage.today.date = "2026-12-17".to_owned();
    usage.today.seconds = seconds;
    host.write(
        &format!("/var/lib/sterenn/parental-controls/{user}.json"),
        &usage.to_json(),
    );
}

/// A child logged in, its session on screen (or behind another account's),
/// saying it is locked or not
pub(crate) fn logged_in(host: &Host, user: &str, shown: bool, locked: bool) {
    host.write(&format!("/sessions/{user}"), "3\n");
    host.write(
        "/sessions/session-3",
        &format!(
            "State={}\nLockedHint={}\nClass=user\n",
            if shown { "active" } else { "online" },
            if locked { "yes" } else { "no" }
        ),
    );
}

/// The programs started that change something: not those only asked
pub(super) fn changes(host: &Host) -> Vec<String> {
    host.calls()
        .into_iter()
        .filter(|call| {
            ![
                "id ",
                "getent ",
                "date ",
                "loginctl show-",
                "nft list",
                "systemctl is-active",
            ]
            .iter()
            .any(|asked| call.starts_with(asked))
        })
        .collect()
}

pub(super) fn used(host: &Host, user: &str) -> u64 {
    let text = std::fs::read_to_string(
        host.path(&format!("/var/lib/sterenn/parental-controls/{user}.json")),
    )
    .unwrap_or_default();
    Usage::from_json(&text).used_today(&now())
}
