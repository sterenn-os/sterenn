// The phones of this account (Control Center > Your phone), through KDE
// Connect's daemon on the session bus. busctl, like the system services
// elsewhere; the first call starts the daemon (D-Bus activation), which
// otherwise only runs for an account that linked a phone
// (sterenn-phone-daemon).

use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const NAME: &str = "org.kde.kdeconnect";
const DAEMON: &str = "/modules/kdeconnect";
const DAEMON_INTERFACE: &str = "org.kde.kdeconnect.daemon";
const DEVICE: &str = "org.kde.kdeconnect.device";
const NOTIFICATIONS: &str = "kdeconnect_notifications";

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

/// busctl's answer as JSON ("data" holds the values); Null when there is none
fn busctl(args: &[&str]) -> Result<Value, String> {
    let output = Command::new("busctl")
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
    let computer = call(DAEMON, DAEMON_INTERFACE, "announcedName", "", &[])?
        .as_str()
        .unwrap_or_default()
        .to_owned();
    // All it knows: the linked ones, and the others it sees now
    let names = call(
        DAEMON,
        DAEMON_INTERFACE,
        "deviceNames",
        "bb",
        &["false", "false"],
    )?;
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
    call(DAEMON, DAEMON_INTERFACE, "forceOnNetworkChange", "", &[]).map(|_| ())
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
            .unwrap_or("The phone's files could not be opened.")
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
