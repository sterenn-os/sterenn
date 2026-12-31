// What the first steps tour reads from the system and changes in it, for the
// person who runs it: blocking functions, called off the window's thread
// (tokio::task::spawn_blocking). Nothing here needs root, except the switch
// to the NVIDIA image, which goes through the Updates app's helper (pkexec).
//
// COSMIC settings are files, one per key, in ~/.config/cosmic/<id>/v1/: the
// desktop watches them and applies a change at once (the same files that
// COSMIC Settings and `ujust toggle-dark-mode` write).

use crate::edition::NvidiaCard;
use crate::host;
use std::collections::BTreeSet;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;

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
    host::env("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

/// An XDG base folder (XDG_CONFIG_HOME, XDG_DATA_HOME...) when it is set to
/// an absolute path, else its default under the home folder (the XDG Base
/// Directory rule: a relative path is ignored)
pub fn xdg(variable: &str, default: &str) -> PathBuf {
    host::env(variable)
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
    let system = host::file("/usr/share/cosmic")
        .join(id)
        .join("v1")
        .join(key);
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
    std::fs::create_dir_all(&dir)
        .and_then(|()| write_whole(&dir.join(key), value))
        .map_err(|error| {
            let error = format!("{}: {error}", dir.join(key).display());
            eprintln!("Could not write the COSMIC setting: {error}");
            error
        })
}

/// Writes a file in one go (a temporary file next to it, renamed): a power
/// cut leaves the old file or the new one, never half of it. One at a time:
/// two choices made at once would share the temporary file
pub fn write_whole(path: &Path, contents: impl AsRef<[u8]>) -> std::io::Result<()> {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|error| error.into_inner());
    let tmp = temporary(path);
    std::fs::write(&tmp, contents)?;
    std::fs::rename(&tmp, path)
}

/// Where a file is written before it takes its place. A COSMIC setting
/// (<id>/v1/<key>) is written above its folder: COSMIC takes any file in it
/// for a change, and would tell the apps the old theme again, at times after
/// the new one
fn temporary(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let folder = path.parent().unwrap_or(Path::new(""));
    let version = |name: &str| name.strip_prefix('v').map(str::parse::<u64>);
    let settings = folder.file_name().and_then(|name| version(name.to_str()?));
    let folder = match settings {
        Some(Ok(_)) => folder.parent().unwrap_or(folder),
        _ => folder,
    };
    folder.join(format!(".{name}.tmp"))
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
    if let Err(error) = tour_keep(name, value) {
        eprintln!("Could not save {name}: {error}");
    }
}

/// The same, for a choice whose failure is shown
pub fn tour_keep(name: &str, value: &str) -> std::io::Result<()> {
    let dir = config_dir().join("sterenn");
    std::fs::create_dir_all(&dir)?;
    write_whole(&dir.join(name), value)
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
/// (sterenn-tour without options or as the first login opens it, not the
/// process that asks)
pub fn tour_opens() -> bool {
    if config_dir().join("sterenn/first-steps-pending").exists() {
        return true;
    }
    let uid = std::fs::metadata("/proc/self").map_or(u32::MAX, |metadata| metadata.uid());
    let me = std::process::id().to_string();
    std::fs::read_dir(host::file("/proc"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name() != me.as_str())
        .filter(|entry| entry.metadata().is_ok_and(|metadata| metadata.uid() == uid))
        .filter_map(|entry| std::fs::read(entry.path().join("cmdline")).ok())
        .any(|cmdline| is_tour(&cmdline))
}

/// Whether a process's command line is the first steps tour's
fn is_tour(cmdline: &[u8]) -> bool {
    let mut words = cmdline
        .split(|byte| *byte == 0)
        .filter(|word| !word.is_empty());
    let program = words.next().unwrap_or_default();
    program.ends_with(b"sterenn-tour")
        && matches!(
            (words.next(), words.next()),
            (None | Some(b"--first-login"), None)
        )
}

/// The wallpapers of Sterenn OS the tour offers, those with a small copy:
/// the image's own release wallpaper (the newest, the default) first, then
/// the others sorted by name. The earlier releases' wallpapers stay in COSMIC
/// Settings. (wallpaper, its small copy)
pub fn wallpapers() -> Vec<(PathBuf, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(host::file(THUMBNAILS)) else {
        return Vec::new();
    };
    let found: Vec<(PathBuf, PathBuf)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter_map(|thumb| {
            let wallpaper = host::file(WALLPAPERS).join(thumb.file_name()?);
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
    // (both themes are tried, the first error is the one told)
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
    let Ok(entries) = std::fs::read_dir(host::file(AVATARS)) else {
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
    host::env("HOME")
        .and_then(|home| std::fs::metadata(home).ok())
        .map(|meta| meta.uid().to_string())
        .unwrap_or_default()
}

/// What a system service answers. The error is what busctl said
fn busctl(args: &[&str]) -> Result<String, String> {
    let output = host::program("busctl")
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
/// to the file when it is a link, as COSMIC Settings' default picture).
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
    path.starts_with(host::file(AVATARS)).then_some(path)
}

/// Whether the account is an administrator (in the wheel group): its
/// password is the one pkexec asks for, and the parents' account (the
/// tour and Control Center offer them the parental controls)
pub fn is_admin() -> bool {
    *ADMIN.get_or_init(in_wheel)
}

static ADMIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// For the tests of the windows, which show both kinds of accounts: what
/// `is_admin` answers from now on. It opens nothing: polkit asks the system.
pub fn show_as_admin(admin: bool) {
    let _ = ADMIN.set(admin);
}

/// Asked each time (is_admin keeps the first answer)
fn in_wheel() -> bool {
    host::program("id")
        .arg("-nG")
        .stderr(Stdio::null())
        .output()
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .split_whitespace()
                .any(|group| group == "wheel")
        })
        // Unknown: no notice about the administrator password, and the
        // parental controls offered (they ask for it themselves)
        .unwrap_or(true)
}

/// What getent answers to a query ("passwd marie"), "" when it knows
/// nothing or is not there
fn getent(args: &[&str]) -> String {
    host::program("getent")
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
    NAMES.get_or_init(admins)
}

/// Asked each time (admin_names keeps the first answer)
fn admins() -> Vec<String> {
    // wheel:x:10:marie,paul
    let group = getent(&["group", "wheel"]);
    group
        .rsplit(':')
        .next()
        .unwrap_or_default()
        .split(',')
        .filter(|login| !login.is_empty())
        .map(first_name_of)
        .collect()
}

/// The first name of an account, as admin_names gives the administrators'
pub fn first_name_of(login: &str) -> String {
    // marie:x:1000:1000:Marie Dupont:/home/marie:/bin/bash
    let account = getent(&["passwd", login]);
    first_name(&account).unwrap_or(login).to_owned()
}

/// The first name of the person whose session this is: "Welcome, Léa" in a
/// child's first steps tour
pub fn own_first_name() -> String {
    first_name_of(&host::env("USER").unwrap_or_default())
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
    host::program("flatpak")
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

/// Whether a flatpak app is there, for everyone or for this account: from its
/// folders alone, as a window asks while it is drawn
pub fn app_installed(app: &str) -> bool {
    [
        host::file("/var/lib/flatpak/app"),
        xdg("XDG_DATA_HOME", ".local/share").join("flatpak/app"),
    ]
    .iter()
    .any(|apps| apps.join(app).is_dir())
}

/// The apps installed at the first boot ([Flatpak Preinstall <id>] sections)
pub fn preinstall_apps() -> Vec<String> {
    preinstall_in(&host::file(PREINSTALL_DIR))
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

/// The first-boot installation is still running: the store's catalog, then
/// the apps
pub fn preinstall_running() -> bool {
    host::program("systemctl")
        .args([
            "is-active",
            "sterenn-flatpak-catalog.service",
            "flatpak-preinstall.service",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .is_ok_and(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|state| state.trim() == "activating")
        })
}

// --- The computer ----------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct Computer {
    /// Online (NetworkManager's connectivity check): None when unknown
    pub online: Option<bool>,
    /// The NVIDIA graphics card, None without one
    pub nvidia: Option<NvidiaCard>,
    /// With the NVIDIA image, a blue screen asks to enroll its driver's key
    pub driver_key: bool,
    /// Firmware updates waiting (fwupd): device names. None when unknown
    pub firmware: Option<Vec<String>>,
    /// A laptop battery whose charge can be capped: whether the cap is on
    pub battery_limit: Option<bool>,
    /// The laptop battery's object in UPower
    pub battery: Option<String>,
}

/// The key that signs NVIDIA's driver, when Secure Boot does not know it yet
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriverKey {
    Missing,
    /// The firmware asks for it at the next restart
    Queued,
}

/// The key that signs NVIDIA's driver, None with Secure Boot off or the key
/// enrolled (the firmware's lists: no root needed, but for what the queue
/// holds: that there is one says enough)
pub fn driver_key() -> Option<DriverKey> {
    const KEY: &str = "/etc/pki/akmods/certs/akmods-ublue.der";
    const QUEUE: &str = "/sys/firmware/efi/efivars/MokNew-605dab50-e046-4300-abb6-3dd810dd8b23";
    // (what it says, whatever its exit code: that one depends on the version)
    let says = |args: &[&str]| {
        host::program("mokutil")
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
            .unwrap_or_default()
    };
    if !host::file(KEY).exists() || !says(&["--sb-state"]).contains("SecureBoot enabled") {
        return None;
    }
    // ("already enrolled", or "already in db")
    if says(&["--test-key", KEY]).contains("is already") {
        None
    } else if host::file(QUEUE).exists() {
        Some(DriverKey::Queued)
    } else {
        Some(DriverKey::Missing)
    }
}

/// The devices with a firmware update from LVFS (fwupd), from the metadata
/// the system already has (fwupd-refresh.timer keeps it fresh): no download,
/// no question. None when fwupd does not answer within `seconds`
pub fn firmware(seconds: u8) -> Option<Vec<String>> {
    let output = host::program("timeout")
        .arg(seconds.to_string())
        .args([
            "fwupdmgr",
            "get-updates",
            "--json",
            "--no-unreported-check",
            "--no-metadata-check",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    // 2: nothing to update (124: no answer in time)
    if output.status.code() == Some(2) {
        return Some(Vec::new());
    }
    if !output.status.success() {
        return None;
    }
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let updated = |device: &&serde_json::Value| {
        device["Releases"]
            .as_array()
            .is_some_and(|releases| !releases.is_empty())
    };
    Some(
        value["Devices"]
            .as_array()?
            .iter()
            .filter(updated)
            .map(|device| device["Name"].as_str().unwrap_or_default().to_owned())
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
    let output = host::program("upower")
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

/// Charging stops at 80% (or the laptop maker's value) when on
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
    let nvidia = crate::edition::nvidia_and_next();
    Computer {
        online: crate::network::online(),
        driver_key: nvidia.is_some() && driver_key().is_some(),
        nvidia,
        firmware: firmware(20),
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
#[path = "system_tests.rs"]
mod tests;
