// The phones of this account (Control Center > Your phone), through KDE
// Connect's daemon on the session bus. busctl, like the system services
// elsewhere. The first call starts the daemon (D-Bus activation), which
// otherwise only runs for an account that linked a phone
// (sterenn-phone-daemon).

use crate::i18n::tr;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use sterenn_apps::host;

const NAME: &str = "org.kde.kdeconnect";
const DAEMON: &str = "/modules/kdeconnect";
const DAEMON_INTERFACE: &str = "org.kde.kdeconnect.daemon";
const DEVICE: &str = "org.kde.kdeconnect.device";
const NOTIFICATIONS: &str = "kdeconnect_notifications";
/// How many times the daemon is asked again while it starts, and how often
const ASKED_AGAIN: usize = 20;
const EVERY: Duration = Duration::from_millis(100);

/// Where linking a phone stands (KDE Connect's pairState)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pair {
    No,
    /// This computer asked, the phone has to accept
    Asked,
    /// The phone asked, this computer has to accept
    AskedByPhone,
    Linked,
}

impl Pair {
    fn from_state(state: i64) -> Pair {
        match state {
            1 => Pair::Asked,
            2 => Pair::AskedByPhone,
            3 => Pair::Linked,
            _ => Pair::No,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Phone {
    pub id: String,
    pub name: String,
    /// On the same network now
    pub reachable: bool,
    pub pair: Pair,
    /// The code both screens show while linking
    pub code: String,
    /// Percent, once the phone told it
    pub battery: Option<u8>,
    /// Its notifications show on this computer
    pub notifications: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// This computer's name, as phones show it
    pub computer: String,
    /// Linked phones first, then the ones nearby
    pub phones: Vec<Phone>,
}

impl State {
    pub fn linked(&self) -> impl Iterator<Item = &Phone> {
        self.phones
            .iter()
            .filter(|phone| phone.pair == Pair::Linked)
    }
}

/// busctl's answer as JSON ("data" holds the values). Null when there is none
fn busctl(args: &[&str]) -> Result<Value, String> {
    let output = host::program("busctl")
        .args(["--user", "--json=short"])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("busctl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "{}\nbusctl {}: {}",
            String::from_utf8_lossy(&output.stderr).trim(),
            args.join(" "),
            output.status
        ));
    }
    if output.stdout.iter().all(u8::is_ascii_whitespace) {
        return Ok(Value::Null);
    }
    serde_json::from_slice(&output.stdout).map_err(|error| error.to_string())
}

/// A method's first answer
fn call(
    path: &str,
    interface: &str,
    method: &str,
    signature: &str,
    args: &[&str],
) -> Result<Value, String> {
    let mut all = vec!["call", NAME, path, interface, method];
    if !signature.is_empty() {
        all.push(signature);
        all.extend_from_slice(args);
    }
    busctl(&all).map(|answer| answer["data"][0].clone())
}

/// The same from the daemon itself. It takes its name on the bus just before
/// it offers this object: the question that starts it can come too early.
fn ask_daemon(method: &str, signature: &str, args: &[&str]) -> Result<Value, String> {
    let ask = || call(DAEMON, DAEMON_INTERFACE, method, signature, args);
    let mut answer = ask();
    for _ in 0..ASKED_AGAIN {
        if !matches!(&answer, Err(error) if error.contains("No such object path")) {
            break;
        }
        std::thread::sleep(EVERY);
        answer = ask();
    }
    answer
}

fn property(path: &str, interface: &str, name: &str) -> Result<Value, String> {
    busctl(&["get-property", NAME, path, interface, name]).map(|answer| answer["data"].clone())
}

fn device(id: &str) -> String {
    format!("{DAEMON}/devices/{id}")
}

/// Phones and tablets: KDE Connect also finds other computers
fn is_phone(kind: &str) -> bool {
    matches!(kind, "smartphone" | "phone" | "tablet")
}

pub fn read() -> Result<State, String> {
    let computer = ask_daemon("announcedName", "", &[])?
        .as_str()
        .unwrap_or_default()
        .to_owned();
    // All it knows: the linked ones, and the others it sees now
    let names = ask_daemon("deviceNames", "bb", &["false", "false"])?;
    let mut phones = Vec::new();
    for (id, name) in names.as_object().into_iter().flatten() {
        let path = device(id);
        if !property(&path, DEVICE, "type")?
            .as_str()
            .is_some_and(is_phone)
        {
            continue;
        }
        let reachable = property(&path, DEVICE, "isReachable")?
            .as_bool()
            .unwrap_or(false);
        let pair = Pair::from_state(property(&path, DEVICE, "pairState")?.as_i64().unwrap_or(0));
        let code = match pair {
            Pair::Asked | Pair::AskedByPhone => property(&path, DEVICE, "verificationKey")?
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            _ => String::new(),
        };
        // (only once linked and there: the plugins are loaded then)
        let there = reachable && pair == Pair::Linked;
        let battery = there
            .then(|| {
                property(
                    &format!("{path}/battery"),
                    "org.kde.kdeconnect.device.battery",
                    "charge",
                )
                .ok()
            })
            .flatten()
            .and_then(|charge| charge.as_i64())
            .and_then(|charge| u8::try_from(charge).ok())
            .filter(|charge| *charge <= 100);
        let notifications = call(&path, DEVICE, "isPluginEnabled", "s", &[NOTIFICATIONS])?
            .as_bool()
            .unwrap_or(false);
        phones.push(Phone {
            id: id.clone(),
            name: name.as_str().unwrap_or(id).to_owned(),
            reachable,
            pair,
            code,
            battery,
            notifications,
        });
    }
    phones.sort_by_key(|phone| (phone.pair != Pair::Linked, crate::i18n::fold(&phone.name)));
    Ok(State { computer, phones })
}

/// Phones that are on but not listed yet answer again
pub fn look_again() -> Result<(), String> {
    ask_daemon("forceOnNetworkChange", "", &[]).map(|_| ())
}

pub fn link(id: &str) -> Result<(), String> {
    call(&device(id), DEVICE, "requestPairing", "", &[]).map(|_| ())
}

/// Says yes to a phone that asked
pub fn accept(id: &str) -> Result<(), String> {
    call(&device(id), DEVICE, "acceptPairing", "", &[]).map(|_| ())
}

/// Stops linking, asked by either side
pub fn cancel(id: &str) -> Result<(), String> {
    call(&device(id), DEVICE, "cancelPairing", "", &[]).map(|_| ())
}

pub fn unlink(id: &str) -> Result<(), String> {
    call(&device(id), DEVICE, "unpair", "", &[]).map(|_| ())
}

pub fn ring(id: &str) -> Result<(), String> {
    let path = format!("{}/findmyphone", device(id));
    call(
        &path,
        "org.kde.kdeconnect.device.findmyphone",
        "ring",
        "",
        &[],
    )
    .map(|_| ())
}

pub fn set_notifications(id: &str, on: bool) -> Result<(), String> {
    let on = if on { "true" } else { "false" };
    call(
        &device(id),
        DEVICE,
        "setPluginEnabled",
        "sb",
        &[NOTIFICATIONS, on],
    )
    .map(|_| ())
}

/// Sends files to the phone: they arrive in its Downloads
pub fn send(id: &str, files: &[PathBuf]) -> Result<(), String> {
    let path = format!("{}/share", device(id));
    let urls: Vec<String> = files.iter().map(|file| file_url(file)).collect();
    let count = urls.len().to_string();
    let mut args = vec![count.as_str()];
    args.extend(urls.iter().map(String::as_str));
    call(
        &path,
        "org.kde.kdeconnect.device.share",
        "shareUrls",
        "as",
        &args,
    )
    .map(|_| ())
}

/// file:// with the path's bytes escaped, but its slashes
fn file_url(path: &std::path::Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut url = String::from("file://");
    for byte in path.as_os_str().as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
                url.push(char::from(*byte));
            }
            _ => url.push_str(&format!("%{byte:02X}")),
        }
    }
    url
}

/// Mounts the phone's files (sshfs) and gives its camera's folder, or all
/// its files when it has none
pub fn photos(id: &str) -> Result<PathBuf, String> {
    let path = format!("{}/sftp", device(id));
    let interface = "org.kde.kdeconnect.device.sftp";
    if !call(&path, interface, "mountAndWait", "", &[])?
        .as_bool()
        .unwrap_or(false)
    {
        let error = call(&path, interface, "getMountError", "", &[])?;
        return Err(error
            .as_str()
            .unwrap_or_else(|| tr("The phone’s files could not be opened."))
            .to_owned());
    }
    let mount = call(&path, interface, "mountPoint", "", &[])?
        .as_str()
        .unwrap_or_default()
        .to_owned();
    let folders = call(&path, interface, "getDirectories", "", &[])?;
    Ok(camera_folder(&folders, &mount))
}

/// The camera's folder among the ones the phone shares (paths to names)
fn camera_folder(folders: &Value, mount: &str) -> PathBuf {
    let paths: Vec<&String> = folders
        .as_object()
        .into_iter()
        .flatten()
        .map(|(path, _)| path)
        .collect();
    paths
        .iter()
        .find(|path| path.trim_end_matches('/').ends_with("/DCIM/Camera"))
        .or_else(|| paths.iter().find(|path| path.contains("/DCIM")))
        .map_or_else(|| PathBuf::from(mount), |path| PathBuf::from(path.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_apps::host::Host;

    /// KDE Connect's daemon as busctl shows it: this computer, a phone
    /// linked and nearby, an old one linked but away, a tablet asking to
    /// link, and a computer
    const DAEMON_ANSWERS: &str = r#"shift 2
case "$*" in
  *announcedName) echo '{"type":"s","data":["Office"]}' ;;
  *deviceNames\ bb\ false\ false) echo '{"type":"a{ss}","data":[{"a1":"Pixel","b2":"Tab","c3":"Desk","d4":"Old phone"}]}' ;;
  */a1\ *\ type|*/d4\ *\ type) echo '{"type":"s","data":"smartphone"}' ;;
  */b2\ *\ type) echo '{"type":"s","data":"tablet"}' ;;
  */c3\ *\ type) echo '{"type":"s","data":"desktop"}' ;;
  */a1\ *isReachable|*/b2\ *isReachable) echo '{"type":"b","data":true}' ;;
  */d4\ *isReachable) echo '{"type":"b","data":false}' ;;
  */a1\ *pairState|*/d4\ *pairState) echo '{"type":"i","data":3}' ;;
  */b2\ *pairState) echo '{"type":"i","data":2}' ;;
  */b2\ *verificationKey) echo '{"type":"s","data":"4F 9A"}' ;;
  */a1/battery\ *charge) echo '{"type":"i","data":80}' ;;
  */a1\ *isPluginEnabled\ s\ kdeconnect_notifications) echo '{"type":"b","data":[true]}' ;;
  *isPluginEnabled\ s\ kdeconnect_notifications) echo '{"type":"b","data":[false]}' ;;
  *) echo "Unknown method" >&2; exit 1 ;;
esac"#;

    fn phone(id: &str, name: &str, reachable: bool, pair: Pair) -> Phone {
        Phone {
            id: id.into(),
            name: name.into(),
            reachable,
            pair,
            code: String::new(),
            battery: None,
            notifications: false,
        }
    }

    #[test]
    fn reads_the_phones_from_kde_connect() {
        let host = Host::new("phones");
        host.program("busctl", DAEMON_ANSWERS);
        let state = read().unwrap();
        assert_eq!(state.computer, "Office");
        // Linked first, by name, and the computer left out. The battery
        // only of a linked phone nearby, the code only while linking
        let pixel = Phone {
            battery: Some(80),
            notifications: true,
            ..phone("a1", "Pixel", true, Pair::Linked)
        };
        let tab = Phone {
            code: "4F 9A".into(),
            ..phone("b2", "Tab", true, Pair::AskedByPhone)
        };
        assert_eq!(
            state.phones,
            [phone("d4", "Old phone", false, Pair::Linked), pixel, tab]
        );
        assert_eq!(state.linked().count(), 2);
        assert!(
            host.calls()
                .iter()
                .all(|call| call.starts_with("busctl --user --json=short "))
        );
        // The daemon away: why, with the call that failed
        host.program("busctl", "echo 'The name is not activatable' >&2; exit 1");
        let error = read().unwrap_err();
        assert!(error.starts_with("The name is not activatable\nbusctl call org.kde.kdeconnect"));
        host.program("busctl", "echo 'not json'");
        assert!(read().is_err());
    }

    #[test]
    fn waits_for_kde_connect_to_start() {
        // Asked twice before it offers its object
        let early =
            "{ echo \"Call failed: No such object path '/modules/kdeconnect'\" >&2; exit 1; }";
        let host = Host::new("phone-start");
        let starting = format!("[ $(wc -l < \"$ROOT/calls\") -gt 2 ] || {early}\n");
        host.program("busctl", &starting);
        assert_eq!(look_again(), Ok(()));
        assert_eq!(host.calls().len(), 3);
        let host = Host::new("phone-start-read");
        host.program("busctl", &(starting + DAEMON_ANSWERS));
        assert_eq!(read().unwrap().computer, "Office");
        // Never ready: its reason, after the last question. A phone gone is
        // not waited for, nor any other error
        host.program("busctl", early);
        let calls = host.calls().len();
        assert!(read().unwrap_err().contains("No such object path"));
        let calls = calls + 1 + ASKED_AGAIN;
        assert_eq!(host.calls().len(), calls);
        assert!(ring("a1").is_err());
        host.program("busctl", "echo 'Access denied' >&2; exit 1");
        assert!(read().is_err());
        assert_eq!(host.calls().len(), calls + 2);
    }

    #[test]
    fn asks_kde_connect_to_link_and_send() {
        let host = Host::new("phone-actions");
        host.program("busctl", "");
        look_again().unwrap();
        link("a1").unwrap();
        accept("a1").unwrap();
        cancel("a1").unwrap();
        unlink("a1").unwrap();
        ring("a1").unwrap();
        set_notifications("a1", false).unwrap();
        send("a1", &[PathBuf::from("/home/lea/photo 1.jpg")]).unwrap();
        let device = "org.kde.kdeconnect /modules/kdeconnect/devices/a1";
        let calls: Vec<String> = host
            .calls()
            .iter()
            .map(|call| call.replace("busctl --user --json=short call ", ""))
            .collect();
        assert_eq!(
            calls,
            [
                "org.kde.kdeconnect /modules/kdeconnect org.kde.kdeconnect.daemon forceOnNetworkChange".to_owned(),
                format!("{device} org.kde.kdeconnect.device requestPairing"),
                format!("{device} org.kde.kdeconnect.device acceptPairing"),
                format!("{device} org.kde.kdeconnect.device cancelPairing"),
                format!("{device} org.kde.kdeconnect.device unpair"),
                format!("{device}/findmyphone org.kde.kdeconnect.device.findmyphone ring"),
                format!(
                    "{device} org.kde.kdeconnect.device setPluginEnabled sb kdeconnect_notifications false"
                ),
                format!(
                    "{device}/share org.kde.kdeconnect.device.share shareUrls as 1 file:///home/lea/photo%201.jpg"
                ),
            ]
        );
    }

    #[test]
    fn opens_the_phone_s_photos() {
        let host = Host::new("phone-photos");
        host.program(
            "busctl",
            r#"case "$*" in
  *mountAndWait) echo '{"type":"b","data":[true]}' ;;
  *mountPoint) echo '{"type":"s","data":["/run/user/1000/a1"]}' ;;
  *getDirectories) echo '{"type":"a{sv}","data":[{"/run/user/1000/a1/DCIM/Camera":{"type":"s","data":"Camera pictures"}}]}' ;;
esac"#,
        );
        assert_eq!(
            photos("a1"),
            Ok(PathBuf::from("/run/user/1000/a1/DCIM/Camera"))
        );
        // Not mounted: the daemon's reason
        host.program(
            "busctl",
            r#"case "$*" in
  *mountAndWait) echo '{"type":"b","data":[false]}' ;;
  *getMountError) echo '{"type":"s","data":["The phone did not answer"]}' ;;
esac"#,
        );
        assert_eq!(photos("a1"), Err("The phone did not answer".to_owned()));
    }

    #[test]
    fn reads_where_linking_stands() {
        assert_eq!(Pair::from_state(0), Pair::No);
        assert_eq!(Pair::from_state(1), Pair::Asked);
        assert_eq!(Pair::from_state(2), Pair::AskedByPhone);
        assert_eq!(Pair::from_state(3), Pair::Linked);
        assert_eq!(Pair::from_state(7), Pair::No);
    }

    #[test]
    fn lists_phones_and_tablets_only() {
        assert!(is_phone("smartphone"));
        assert!(is_phone("tablet"));
        assert!(!is_phone("desktop"));
        assert!(!is_phone("laptop"));
        assert!(!is_phone("tv"));
    }

    #[test]
    fn sends_files_by_their_url() {
        assert_eq!(
            file_url(std::path::Path::new("/var/home/demo/Mes photos/été #1.jpg")),
            "file:///var/home/demo/Mes%20photos/%C3%A9t%C3%A9%20%231.jpg"
        );
    }

    #[test]
    fn opens_the_camera_folder() {
        let mount = "/run/user/1000/a1b2";
        // busctl --json=short: a{sv}, each value with its type
        let folders: Value = serde_json::from_str(
            r#"{"/run/user/1000/a1b2/storage/emulated/0":{"type":"s","data":"All files"},
                "/run/user/1000/a1b2/storage/emulated/0/DCIM/Camera":{"type":"s","data":"Camera pictures"}}"#,
        )
        .unwrap();
        assert_eq!(
            camera_folder(&folders, mount),
            PathBuf::from("/run/user/1000/a1b2/storage/emulated/0/DCIM/Camera")
        );
        // Another phone app: a DCIM folder, not its Camera
        let folders: Value = serde_json::from_str(
            r#"{"/run/user/1000/a1b2/sdcard":{"type":"s","data":"All files"},
                "/run/user/1000/a1b2/sdcard/DCIM":{"type":"s","data":"Photos"}}"#,
        )
        .unwrap();
        assert_eq!(
            camera_folder(&folders, mount),
            PathBuf::from("/run/user/1000/a1b2/sdcard/DCIM")
        );
        // Nothing shared by name: all its files
        assert_eq!(camera_folder(&Value::Null, mount), PathBuf::from(mount));
    }
}
