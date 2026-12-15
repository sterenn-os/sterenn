// What the first steps tour reads from the system and changes in it, for the
// person who runs it: blocking functions, called off the window's thread
// (tokio::task::spawn_blocking). Nothing here needs root, except the switch
// to the NVIDIA image, which goes through the Updates app's helper (pkexec).
//
// COSMIC settings are files, one per key, in ~/.config/cosmic/<id>/v1/: the
// desktop watches them and applies a change at once (the same files that
// COSMIC Settings and `ujust toggle-dark-mode` write).

use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Apps installed at the first boot (flatpak-preinstall.service)
const PREINSTALL_DIR: &str = "/usr/share/flatpak/preinstall.d";
pub const WALLPAPERS: &str = "/usr/share/backgrounds/sterenn";
/// Small copies of the wallpapers, for the tour (branding/tour/thumbnails.py)
pub const THUMBNAILS: &str = "/usr/share/sterenn/wallpapers";
pub const AVATARS: &str = "/usr/share/pixmaps/faces";
/// Homebrew, set up at the first boot (ublue-os/brew)
pub const UPDATES_HELPER: &str = "/usr/libexec/sterenn-updates-helper";

/// A program the system has: an absolute path, or a name in PATH
pub fn in_path(program: &str) -> bool {
    if program.starts_with('/') {
        return Path::new(program).is_file();
    }
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// The home folder ("/" when HOME is not set)
pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// An XDG base folder (XDG_CONFIG_HOME, XDG_DATA_HOME...) when it is set to
/// an absolute path, else its default under the home folder (the XDG Base
/// Directory rule: a relative path is ignored)
pub fn xdg(variable: &str, default: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home().join(default))
}

pub fn config_dir() -> PathBuf {
    xdg("XDG_CONFIG_HOME", ".config")
}

/// A COSMIC setting: the person's value, else the system default
pub fn cosmic_read(id: &str, key: &str) -> Option<String> {
    let user = config_dir().join("cosmic").join(id).join("v1").join(key);
    let system = Path::new("/usr/share/cosmic").join(id).join("v1").join(key);
    std::fs::read_to_string(user)
        .or_else(|_| std::fs::read_to_string(system))
        .ok()
        .map(|value| value.trim().to_owned())
}

/// Writes a COSMIC setting in one go (a temporary file renamed), so the
/// desktop never reads half of it. The error says which file and why: the
/// technical details of the card that tells it did not work (failure.rs).
pub fn cosmic_write(id: &str, key: &str, value: &str) -> Result<(), String> {
    let dir = config_dir().join("cosmic").join(id).join("v1");
    let tmp = dir.join(format!(".{key}.tmp"));
    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&tmp, value))
        .and_then(|()| std::fs::rename(&tmp, dir.join(key)))
        .map_err(|error| {
            let error = format!("{}: {error}", dir.join(key).display());
            eprintln!("Could not write the COSMIC setting: {error}");
            error
        })
}

/// Writes a file in one go (a temporary file next to it, renamed): a power
/// cut leaves the old file or the new one, never half of it
pub fn write_whole(path: &Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// The tour's own memory (~/.config/sterenn/<name>)
pub fn tour_read(name: &str) -> Option<String> {
    std::fs::read_to_string(config_dir().join("sterenn").join(name))
        .ok()
        .map(|value| value.trim().to_owned())
}

/// Takes one away (nothing to do when it is not there)
pub fn tour_forget(name: &str) {
    let path = config_dir().join("sterenn").join(name);
    if let Err(error) = std::fs::remove_file(path)
        && error.kind() != std::io::ErrorKind::NotFound
    {
        eprintln!("Could not remove {name}: {error}");
    }
}

pub fn tour_write(name: &str, value: &str) {
    let dir = config_dir().join("sterenn");
    if let Err(error) =
        std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(dir.join(name), value))
    {
        eprintln!("Could not save {name}: {error}");
    }
}

// --- Look ----------------------------------------------------------------

pub fn is_dark() -> bool {
    cosmic_read("com.system76.CosmicTheme.Mode", "is_dark").as_deref() != Some("false")
}

/// Dark or light theme. Automatic switching at sunrise and sunset would undo
/// the choice: it is turned off, like `ujust toggle-dark-mode` does.
pub fn set_dark(dark: bool) -> Result<(), String> {
    let id = "com.system76.CosmicTheme.Mode";
    if cosmic_read(id, "auto_switch").as_deref() == Some("true") {
        cosmic_write(id, "auto_switch", "false")?;
    }
    cosmic_write(id, "is_dark", if dark { "true" } else { "false" })
}

/// The Fedora release of a release wallpaper (sterenn-45-polaris.jpg: 45),
/// None for the others
fn release_of(wallpaper: &Path) -> Option<u32> {
    let stem = wallpaper.file_stem()?.to_str()?.strip_prefix("sterenn-")?;
    stem.split_once('-')?.0.parse().ok()
}

/// Whether this is the wallpaper of a release (named after its star)
pub fn release_wallpaper(wallpaper: &Path) -> bool {
    release_of(wallpaper).is_some()
}

/// Whether the first steps tour is still to open, or open, in this session
/// (sterenn-tour without options, not the process that asks)
pub fn tour_opens() -> bool {
    if config_dir().join("sterenn/first-steps-pending").exists() {
        return true;
    }
    let uid = std::fs::metadata("/proc/self").map_or(u32::MAX, |metadata| metadata.uid());
    let me = std::process::id().to_string();
    std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name() != me.as_str())
        .filter(|entry| entry.metadata().is_ok_and(|metadata| metadata.uid() == uid))
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .any(|cmdline| {
            let mut words = cmdline
                .split(|byte| *byte == 0)
                .filter(|word| !word.is_empty());
            let program = words.next().unwrap_or_default();
            program.ends_with(b"sterenn-tour") && words.next().is_none()
        })
}

/// The wallpapers of Sterenn OS the tour offers, those with a small copy:
/// the image's own release wallpaper (the newest, the default) first, then
/// the others sorted by name; the earlier releases' wallpapers stay in COSMIC
/// Settings. (wallpaper, its small copy)
pub fn wallpapers() -> Vec<(PathBuf, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(THUMBNAILS) else {
        return Vec::new();
    };
    let found: Vec<(PathBuf, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|thumb| {
            let wallpaper = Path::new(WALLPAPERS).join(thumb.file_name()?);
            wallpaper.is_file().then_some((wallpaper, thumb))
        })
        .collect();
    tour_wallpapers(found)
}

/// The newest release wallpaper first, the other release wallpapers left
/// out, the rest sorted by name
fn tour_wallpapers(mut found: Vec<(PathBuf, PathBuf)>) -> Vec<(PathBuf, PathBuf)> {
    let newest = found
        .iter()
        .filter_map(|(wallpaper, _)| release_of(wallpaper))
        .max();
    found.retain(|(wallpaper, _)| {
        release_of(wallpaper).is_none() || release_of(wallpaper) == newest
    });
    found.sort_by(|a, b| {
        (release_of(&a.0).is_none(), &a.0).cmp(&(release_of(&b.0).is_none(), &b.0))
    });
    found
}

/// The wallpaper settings, one per theme (dark, light): COSMIC 1.12's
/// cosmic-bg reads these (cosmic-bg-config's Mode::config_name), and the
/// older com.system76.CosmicBackground only once, to fill them when they
/// are empty
pub const BACKGROUNDS: [&str; 2] = [
    "com.system76.CosmicBackground.Dark",
    "com.system76.CosmicBackground.Light",
];

/// The wallpaper shown now: its file, from the background setting of the
/// current theme
pub fn current_wallpaper() -> Option<PathBuf> {
    let id = if is_dark() {
        BACKGROUNDS[0]
    } else {
        BACKGROUNDS[1]
    };
    let all = cosmic_read(id, "all")?;
    let start = all.find("Path(\"")? + "Path(\"".len();
    let end = start + all[start..].find('"')?;
    Some(PathBuf::from(&all[start..end]))
}

/// The same wallpaper on every screen, in the dark and the light theme.
/// Only the picture of each setting (the person's, else Sterenn OS's
/// default in /usr/share/cosmic) changes: the other fields, including any
/// a new COSMIC adds, stay as they are.
pub fn set_wallpaper(path: &Path) -> Result<(), String> {
    let source = format!("Path({:?})", path.to_string_lossy());
    // (both themes are tried; the first error is the one told)
    let mut done = Ok(());
    for id in BACKGROUNDS {
        let value = cosmic_read(id, "all")
            .and_then(|entry| with_source(&entry, &source))
            .unwrap_or_else(|| {
                format!(
                    "(\n    output: \"all\",\n    source: {source},\n    filter_by_theme: true,\n    rotation_frequency: 300,\n    filter_method: Lanczos,\n    scaling_mode: Zoom,\n    sampling_method: Alphanumeric,\n)"
                )
            });
        let written =
            cosmic_write(id, "same-on-all", "true").and_then(|()| cosmic_write(id, "all", &value));
        done = done.and(written);
    }
    done
}

/// A background entry (RON) with its `source` replaced: None when it has
/// no `source: Path("...")` field
fn with_source(entry: &str, source: &str) -> Option<String> {
    let start = entry.find("source:")? + "source:".len();
    let rest = &entry[start..];
    let value_start = start + (rest.len() - rest.trim_start().len());
    let value = &entry[value_start..];
    if !value.starts_with("Path(\"") {
        return None;
    }
    // The end of the quoted path (escaped quotes skipped), then ")"
    let mut escaped = false;
    let mut end = None;
    for (i, c) in value.char_indices().skip("Path(\"".len()) {
        match c {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '"' => {
                end = Some(i);
                break;
            }
            _ => {}
        }
    }
    let end = end?;
    value[end + 1..]
        .starts_with(')')
        .then(|| format!("{}{}{}", &entry[..value_start], source, &value[end + 2..]))
}

/// Sterenn OS's avatars (512 x 512 PNG), sorted by name. Links are left out:
/// pop-robot.png, COSMIC Settings' default picture, is a link to planet.png
/// and would show the planet twice.
pub fn avatars() -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(AVATARS) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    found.sort();
    found
}

fn uid() -> String {
    // The user's own files are theirs: the owner of the home folder
    std::env::var_os("HOME")
        .and_then(|home| std::fs::metadata(home).ok())
        .map(|meta| meta.uid().to_string())
        .unwrap_or_default()
}

/// What a system service answers; the error is what busctl said
fn busctl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("busctl")
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("busctl: {error}"))?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(format!(
            "{}\nbusctl {}: {}",
            String::from_utf8_lossy(&output.stderr).trim(),
            args.join(" "),
            output.status
        ))
    }
}

/// The account's object in AccountsService
fn account() -> Option<String> {
    let reply = busctl(&[
        "call",
        "org.freedesktop.Accounts",
        "/org/freedesktop/Accounts",
        "org.freedesktop.Accounts",
        "FindUserById",
        "x",
        &uid(),
    ])
    .ok()?;
    // o "/org/freedesktop/Accounts/User1000"
    Some(reply.split('"').nth(1)?.to_owned())
}

/// The profile picture (login screen, panel): AccountsService keeps a copy
/// of the file. Anyone can change their own (polkit allows it).
pub fn set_avatar(path: &Path) -> Result<(), String> {
    let account = account().ok_or("AccountsService does not know this account")?;
    busctl(&[
        "call",
        "org.freedesktop.Accounts",
        &account,
        "org.freedesktop.Accounts.User",
        "SetIconFile",
        "s",
        &path.to_string_lossy(),
    ])
    .map(|_| ())
}

/// The account's picture when it is one of Sterenn OS's avatars (followed
/// to the file when it is a link, as COSMIC Settings' default picture);
/// None for a photo of one's own or no picture
pub fn current_avatar() -> Option<PathBuf> {
    let account = account()?;
    let reply = busctl(&[
        "get-property",
        "org.freedesktop.Accounts",
        &account,
        "org.freedesktop.Accounts.User",
        "IconFile",
    ])
    .ok()?;
    // s "/usr/share/pixmaps/faces/rocket.png"
    let path = std::fs::canonicalize(reply.split('"').nth(1)?).ok()?;
    path.starts_with(AVATARS).then_some(path)
}

/// Whether the account is an administrator (in the wheel group): its
/// password is the one pkexec asks for, and the parents' account (the
/// tour and Control Center offer them the parental controls)
pub fn is_admin() -> bool {
    static ADMIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ADMIN.get_or_init(|| {
        Command::new("id")
            .arg("-nG")
            .stderr(Stdio::null())
            .output()
            .map(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .split_whitespace()
                    .any(|group| group == "wheel")
            })
            // Unknown: no notice about the administrator password, and
            // the parental controls offered (they ask for it themselves)
            .unwrap_or(true)
    })
}

/// What getent answers to a query ("passwd marie"), "" when it knows
/// nothing or is not there
fn getent(args: &[&str]) -> String {
    Command::new("getent")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

/// The administrators' first names, as their accounts give them (the
/// first word of the full name, else the login): the wheel group's
/// members, which every account can read. For "A padlock marks what asks
/// for Marie's password" (Control Center, on a child's account)
pub fn admin_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        // wheel:x:10:marie,paul
        let group = getent(&["group", "wheel"]);
        group
            .rsplit(':')
            .next()
            .unwrap_or_default()
            .split(',')
            .filter(|login| !login.is_empty())
            .map(|login| {
                // marie:x:1000:1000:Marie Dupont:/home/marie:/bin/bash
                let account = getent(&["passwd", login]);
                first_name(&account).unwrap_or(login).to_owned()
            })
            .collect()
    })
}

/// The first name of an account, as admin_names gives the administrators'
pub fn first_name_of(login: &str) -> String {
    let account = getent(&["passwd", login]);
    first_name(&account).unwrap_or(login).to_owned()
}

/// The first name of the person whose session this is: "Welcome, Léa" in a
/// child's first steps tour
pub fn own_first_name() -> String {
    first_name_of(&std::env::var("USER").unwrap_or_default())
}

/// The first word of the full name of an account (a line of passwd), if
/// it has one
fn first_name(account: &str) -> Option<&str> {
    account
        .split(':')
        .nth(4)?
        .split(',')
        .next()?
        .split_whitespace()
        .next()
}

/// Windows side by side (tiling) on every workspace, as the panel's tiling
/// button and Super + Y do
pub fn tiling() -> bool {
    cosmic_read("com.system76.CosmicComp", "autotile").as_deref() == Some("true")
}

pub fn set_tiling(on: bool) -> Result<(), String> {
    cosmic_write(
        "com.system76.CosmicComp",
        "autotile",
        if on { "true" } else { "false" },
    )
}

// --- Apps ----------------------------------------------------------------

/// The flatpak apps installed for everyone (where the first-boot apps and
/// COSMIC Store put them)
pub fn installed_apps() -> BTreeSet<String> {
    Command::new("flatpak")
        .args(["list", "--system", "--app", "--columns=application"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// The apps installed at the first boot ([Flatpak Preinstall <id>] sections)
pub fn preinstall_apps() -> Vec<String> {
    preinstall_in(Path::new(PREINSTALL_DIR))
}

/// The apps the files of a folder ask flatpak to install at the first boot,
/// each once, sorted
fn preinstall_in(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut apps = Vec::new();
    for entry in entries.flatten() {
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in text.lines() {
            if let Some(id) = line
                .trim()
                .strip_prefix("[Flatpak Preinstall ")
                .and_then(|rest| rest.strip_suffix(']'))
            {
                // Runtimes (themes) are not apps the person waits for
                if !id.starts_with("org.gtk.Gtk3theme.") {
                    apps.push(id.to_owned());
                }
            }
        }
    }
    apps.sort();
    apps.dedup();
    apps
}

/// The first-boot installation is still running
pub fn preinstall_running() -> bool {
    Command::new("systemctl")
        .args(["is-active", "flatpak-preinstall.service"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| {
            matches!(
                String::from_utf8_lossy(&output.stdout).trim(),
                "activating" | "reloading"
            )
        })
}

// --- The computer ----------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Computer {
    /// Online (NetworkManager's connectivity check): None when unknown
    pub online: Option<bool>,
    /// An NVIDIA graphics card, and whether this image has its driver
    pub nvidia: Option<bool>,
    /// Secure Boot is on (the NVIDIA image's key must then be enrolled)
    pub secure_boot: bool,
    /// Firmware updates waiting (fwupd): device names. None when unknown
    pub firmware: Option<Vec<String>>,
    /// A laptop battery whose charge can be capped: whether the cap is on
    pub battery_limit: Option<bool>,
    /// The laptop battery's object in UPower
    pub battery: Option<String>,
}

fn secure_boot() -> bool {
    Command::new("mokutil")
        .arg("--sb-state")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains("SecureBoot enabled"))
}

/// Firmware updates from LVFS (fwupd), from the metadata the system already
/// has (fwupd-refresh.timer keeps it fresh): no download, no question
fn firmware() -> Option<Vec<String>> {
    let mut child = Command::new("fwupdmgr")
        .args([
            "get-updates",
            "--json",
            "--no-unreported-check",
            "--no-metadata-check",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    // fwupd can be slow to answer: give up after 20 seconds
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut out = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
    let json: serde_json::Value = serde_json::from_str(&out).ok()?;
    let devices = json.get("Devices")?.as_array()?;
    Some(
        devices
            .iter()
            .filter(|device| {
                device
                    .get("Releases")
                    .and_then(|releases| releases.as_array())
                    .is_some_and(|releases| !releases.is_empty())
            })
            .filter_map(|device| device.get("Name")?.as_str().map(str::to_owned))
            .collect(),
    )
}

fn upower_property(device: &str, name: &str) -> Option<String> {
    let reply = busctl(&[
        "get-property",
        "org.freedesktop.UPower",
        device,
        "org.freedesktop.UPower.Device",
        name,
    ])
    .ok()?;
    // "b true"
    reply.split_whitespace().nth(1).map(str::to_owned)
}

/// The laptop's own battery (not a mouse's), when its charge can be capped:
/// (its object, whether the cap is on). Same rules as
/// `ujust toggle-battery-limit`.
fn battery() -> Option<(String, bool)> {
    let output = Command::new("upower")
        .arg("--enumerate")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let list = String::from_utf8_lossy(&output.stdout);
    let device = list
        .lines()
        .map(str::trim)
        .filter(|path| path.contains("/battery_"))
        .find(|path| upower_property(path, "PowerSupply").as_deref() == Some("true"))?
        .to_owned();
    if upower_property(&device, "ChargeThresholdSupported").as_deref() != Some("true") {
        return None;
    }
    let enabled = upower_property(&device, "ChargeThresholdEnabled").as_deref() == Some("true");
    Some((device, enabled))
}

/// Charging stops at 80 % (or the laptop maker's value) when on
pub fn set_battery_limit(device: &str, on: bool) -> Result<(), String> {
    busctl(&[
        "call",
        "org.freedesktop.UPower",
        device,
        "org.freedesktop.UPower.Device",
        "EnableChargeThreshold",
        "b",
        if on { "true" } else { "false" },
    ])
    .map(|_| ())
}

pub fn computer() -> Computer {
    let (battery, battery_limit) = match battery() {
        Some((device, on)) => (Some(device), Some(on)),
        None => (None, None),
    };
    let nvidia = crate::edition::nvidia();
    Computer {
        online: crate::network::online(),
        secure_boot: nvidia.is_some() && secure_boot(),
        nvidia,
        firmware: firmware(),
        battery,
        battery_limit,
    }
}

// --- Files that do not install here ------------------------------------------

/// The kind of a file that cannot be installed on Sterenn OS
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Package {
    Windows,
    Debian,
    Rpm,
}

pub fn package_kind(path: &Path) -> Package {
    match path
        .extension()
        .map(|ext| ext.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("deb") => Package::Debian,
        Some("rpm") => Package::Rpm,
        _ => Package::Windows,
    }
}

/// What to search for in COSMIC Store from a file name:
/// "SpotifySetup.exe" -> "spotify",
/// "google-chrome-stable_current_amd64.deb" -> "google chrome"
pub fn search_term(path: &Path) -> String {
    const NOISE: &[&str] = &[
        "setup",
        "installer",
        "install",
        "full",
        "x64",
        "x86",
        "win",
        "win32",
        "win64",
        "windows",
        "amd64",
        "arm64",
        "aarch64",
        "i386",
        "i686",
        "x86_64",
        "noarch",
        "linux",
        "latest",
        "stable",
        "current",
        "release",
        "portable",
        "offline",
        "online",
        "web",
        "user",
        "system",
        "deb",
        "rpm",
        "exe",
        "msi",
        "ubuntu",
        "debian",
        "fedora",
        "el8",
        "el9",
        "el10",
        "bin",
        "pkg",
        "package",
    ];
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    // "SpotifySetup" -> "Spotify Setup"
    let mut spaced = String::new();
    let mut previous_lower = false;
    for c in stem.chars() {
        if c.is_uppercase() && previous_lower {
            spaced.push(' ');
        }
        previous_lower = c.is_lowercase();
        spaced.push(c);
    }
    let mut words: Vec<String> = spaced
        .split(|c: char| !c.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|word| !word.is_empty())
        .collect();
    // "Set-Up" and "SetUp" are "setup" in two words
    while let Some(at) = words.windows(2).position(|pair| pair == ["set", "up"]) {
        words.splice(at..at + 2, ["setup".to_owned()]);
    }
    let words: Vec<String> = words
        .into_iter()
        // Versions, build numbers and the like
        .filter(|word| !word.chars().any(|c| c.is_ascii_digit()))
        .filter(|word| !NOISE.contains(&word.as_str()))
        .take(2)
        .collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_an_administrator_by_first_name() {
        assert_eq!(
            first_name("marie:x:1000:1000:Marie Dupont:/home/marie:/bin/bash"),
            Some("Marie")
        );
        assert_eq!(
            first_name("paul:x:1001:1001:Paul,,,:/home/paul:/bin/bash"),
            Some("Paul")
        );
        assert_eq!(first_name("admin:x:1002:1002::/home/admin:/bin/bash"), None);
        assert_eq!(first_name(""), None);
    }

    #[test]
    fn tour_offers_the_newest_release_wallpaper_first() {
        let pair = |name: &str| {
            (
                PathBuf::from(format!("/bg/{name}")),
                PathBuf::from(format!("/th/{name}")),
            )
        };
        let found = [
            "sterenn-supernova.jpg",
            "sterenn-46-arcturus.jpg",
            "sterenn-aurora.jpg",
            "sterenn-45-polaris.jpg",
        ]
        .map(pair)
        .to_vec();
        let names: Vec<PathBuf> = tour_wallpapers(found)
            .into_iter()
            .map(|(wallpaper, _)| wallpaper)
            .collect();
        assert_eq!(
            names,
            [
                "/bg/sterenn-46-arcturus.jpg",
                "/bg/sterenn-aurora.jpg",
                "/bg/sterenn-supernova.jpg"
            ]
            .map(PathBuf::from)
        );
        assert!(release_wallpaper(Path::new("/bg/sterenn-45-polaris.jpg")));
        assert!(!release_wallpaper(Path::new("/bg/sterenn-star-trails.jpg")));
        assert_eq!(
            crate::style::image_name(Path::new("/bg/sterenn-45-polaris.jpg")),
            "polaris"
        );
    }

    #[test]
    fn wallpaper_entry() {
        let entry =
            "(\n    output: \"all\",\n    source: Path(\"/a/b.jpg\"),\n    new_field: 3,\n)";
        assert_eq!(
            with_source(entry, "Path(\"/c d.jpg\")").as_deref(),
            Some("(\n    output: \"all\",\n    source: Path(\"/c d.jpg\"),\n    new_field: 3,\n)")
        );
        assert_eq!(
            with_source("(source: Color(Single([0.0, 0.0, 0.0])))", "x"),
            None
        );
        assert_eq!(with_source("(output: \"all\")", "x"), None);
        assert!(
            with_source(
                "(source: Path(\"/q\\\"uote.jpg\"), x: 1)",
                "Path(\"/n.jpg\")"
            )
            .is_some_and(|e| e == "(source: Path(\"/n.jpg\"), x: 1)")
        );
    }

    #[test]
    fn lists_the_apps_of_the_first_boot() {
        let dir = std::env::temp_dir().join(format!("sterenn-preinstall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(preinstall_in(&dir).is_empty());
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("sterenn.preinstall"),
            "[Flatpak Preinstall org.mozilla.firefox]\nBranch=stable\nIsRuntime=false\n\n\
             # A theme for older apps: not an app the person waits for\n\
             [Flatpak Preinstall org.gtk.Gtk3theme.adw-gtk3-dark]\nIsRuntime=true\n\n\
             \t[Flatpak Preinstall com.github.tchx84.Flatseal]  \n\
             [Flatpak Preinstall]\n[Other org.example.App]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("more.preinstall"),
            "[Flatpak Preinstall be.alexandervanhee.gradia]\n\
             [Flatpak Preinstall org.mozilla.firefox]\n",
        )
        .unwrap();
        assert_eq!(
            preinstall_in(&dir),
            [
                "be.alexandervanhee.gradia",
                "com.github.tchx84.Flatseal",
                "org.mozilla.firefox",
            ]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn search_terms() {
        for (file, term) in [
            ("SpotifySetup.exe", "spotify"),
            ("setup-spotify.exe", "spotify"),
            ("google-chrome-stable_current_amd64.deb", "google chrome"),
            ("code_1.95.3-1731513102_amd64.deb", "code"),
            ("ZoomInstallerFull.exe", "zoom"),
            ("discord-0.0.75.deb", "discord"),
            ("vlc-3.0.21-win64.exe", "vlc"),
            ("steam_latest.deb", "steam"),
            ("teamviewer.x86_64.rpm", "teamviewer"),
            ("Photoshop_Set-Up.exe", "photoshop"),
            ("FirefoxSetUp.exe", "firefox"),
        ] {
            assert_eq!(search_term(Path::new(file)), term, "{file}");
        }
    }
}
