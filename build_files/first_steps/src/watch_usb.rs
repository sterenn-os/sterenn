// USB sticks, memory cards and external drives, in the session of the person
// who opened them (UDisks mounts them in /run/media/<user>/). What is saved
// to a FAT, exFAT or NTFS one is written within seconds (syncfs once
// something was written), so that it is there when the stick is pulled out.
// A notification says when it can be unplugged after Eject, when it is still
// in use, and when it was pulled out just after something was written to it.
// The kernel's share of the write cache for each stick is set apart, by
// 60-sterenn-usb-cache.rules. `Disks` decides, `Usb` talks to the buses.

use super::{Notice, Notices, header, signals};
use crate::i18n::{fill, tr};
use std::collections::HashMap;
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::Instant;
use zbus::message::Type;
use zbus::{Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant, Variant};

pub const TEXTS: &[&str] = &[
    "Writing to “{}”…",
    "Don’t unplug it yet.",
    "You can unplug “{}”",
    "Everything copied to it is saved.",
    "“{}” is still in use",
    "Close the files and apps that use it, then eject it again.",
    "“{}” was unplugged too early",
    "Files copied to it just before may be incomplete. Next time, eject it in Files first.",
    "{} Volume",
];

/// How often a stick is looked at: what was written to it, and its free space
const TICK: Duration = Duration::from_secs(1);
/// Nothing written to any stick for this long (since it was mounted or
/// last written to): looked at every QUIET_TICK instead
const QUIET: Duration = Duration::from_secs(60);
const QUIET_TICK: Duration = Duration::from_secs(5);
/// Written to this lately: pulling it out may have cut something short
const RECENT: Duration = Duration::from_secs(10);
/// An Eject still writing after this says so
const SLOW: Duration = Duration::from_secs(2);
/// After Unmount, "You can unplug" waits this long for what comes next: a
/// format in Disks, a mount again
const SETTLE: Duration = Duration::from_secs(2);
/// No longer mounted, not by Unmount: pulled out if it disappears within this
const GONE: Duration = Duration::from_secs(5);
/// File systems whose writes wait in the cache: the others keep a journal
const FLUSHED: &[&str] = &["vfat", "exfat", "ntfs"];
const ICON: &str = "drive-removable-media";
const SYSTEM: &str = "Sterenn OS";

const UDISKS: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const JOB: &str = "org.freedesktop.UDisks2.Job";
const DRIVES: &str = "/org/freedesktop/UDisks2/drives/";
/// Jobs that are part of an Eject: the others on a drive (a format, a mount)
/// mean it is not about to be unplugged. Its last step, a power-off, has no
/// job: the drive just goes.
const EJECTING: &[&str] = &["filesystem-unmount", "encrypted-lock", "drive-eject"];

type Properties = HashMap<String, OwnedVariant>;
type Interfaces = HashMap<String, Properties>;

/// Everything UDisks says: it only sends signals, to everyone
pub async fn subscribe(system: &Connection) -> zbus::Result<MessageStream> {
    signals(
        system,
        MatchRule::builder().msg_type(Type::Signal).sender(UDISKS),
    )
    .await
}

/// A file system of this person's on a stick, card or external drive
#[derive(Clone, Debug, Default)]
pub struct Volume {
    pub mount: String,
    name: String,
    drive: String,
    /// The kernel's name of its device (sdb1), for what was written to it
    device: String,
    /// Written within seconds (FAT, exFAT, NTFS)
    flushed: bool,
    /// What was read last: sectors written, and (size, free) in blocks
    written: Option<u64>,
    free: Option<(u64, u64)>,
    /// When something was last written to it
    active: Option<Instant>,
    /// When it was mounted or last written to (QUIET)
    calm: Option<Instant>,
    /// Written to since its last flush
    wanted: bool,
    flushing: bool,
    /// Being unmounted (the job), and whether a flush of ours ran meanwhile
    /// (its folder open, an unmount fails)
    unmounting: Option<String>,
    flush_in_unmount: bool,
    /// Unmount again once the flush is over, once
    retry: bool,
    retried: bool,
    /// Unmounted by an unmount that went well
    clean: bool,
    /// No longer mounted, without an unmount: since when
    gone: Option<Instant>,
}

/// What was read of a volume at a tick
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub written: Option<u64>,
    pub free: Option<(u64, u64)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Say {
    Writing,
    CanUnplug,
    InUse,
    TooEarly,
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// A notification about a drive, with the name of the stick
    Say(String, Say, String),
    /// Writes what waits for a volume: its object, its folder
    Flush(String, String),
    /// Unmounts a volume again (its object)
    Unmount(String),
}

#[derive(Debug)]
struct Job {
    operation: String,
    objects: Vec<String>,
    ours: bool,
}

/// What is about to be said of a drive, and its name
#[derive(Debug, Default)]
struct DriveState {
    name: String,
    writing: Option<Instant>,
    unplug: Option<Instant>,
}

pub struct Disks {
    uid: u32,
    /// Where UDisks mounts this person's disks: /run/media/<user>/
    media: String,
    objects: HashMap<String, Interfaces>,
    /// By the object of their block device
    volumes: HashMap<String, Volume>,
    jobs: HashMap<String, Job>,
    drives: HashMap<String, DriveState>,
    tick: Option<Instant>,
}

impl Disks {
    pub fn new(uid: u32, user: &str) -> Disks {
        Disks {
            uid,
            media: format!("/run/media/{user}/"),
            objects: HashMap::new(),
            volumes: HashMap::new(),
            jobs: HashMap::new(),
            drives: HashMap::new(),
            tick: None,
        }
    }

    fn property(&self, object: &str, interface: &str, key: &str) -> Option<&Variant<'static>> {
        self.objects
            .get(object)?
            .get(interface)?
            .get(key)
            .map(|value| &**value)
    }

    /// What UDisks has at the start: the disks already mounted are looked
    /// after too (all known first: an encrypted one needs the one under it)
    pub fn load(&mut self, objects: Vec<(String, Interfaces)>, now: Instant) {
        self.objects.extend(objects);
        let mounted: Vec<String> = self
            .objects
            .iter()
            .filter(|(_, interfaces)| interfaces.contains_key(FILESYSTEM))
            .map(|(object, _)| object.clone())
            .collect();
        for object in mounted {
            self.refresh(&object, now);
        }
    }

    /// Objects and interfaces that appeared
    pub fn added(&mut self, object: &str, interfaces: Interfaces, now: Instant) -> Vec<Action> {
        let job = interfaces.contains_key(JOB);
        self.objects
            .entry(object.to_owned())
            .or_default()
            .extend(interfaces);
        if job {
            self.job_started(object, now);
            Vec::new()
        } else {
            self.refresh(object, now)
        }
    }

    pub fn removed(
        &mut self,
        object: &str,
        interfaces: &[String],
        now: Instant,
        read: &dyn Fn(&Volume) -> Reading,
    ) -> Vec<Action> {
        let mut actions = Vec::new();
        if interfaces.iter().any(|i| i == BLOCK || i == FILESYSTEM)
            && let Some(volume) = self.volumes.remove(object)
            && !volume.clean
            && recent(&volume, now, read(&volume))
        {
            let name = self.name_of(&volume.drive, &volume.name);
            actions.push(Action::Say(volume.drive.clone(), Say::TooEarly, name));
        }
        if let Some(known) = self.objects.get_mut(object) {
            for interface in interfaces {
                known.remove(interface);
            }
            if known.is_empty() {
                self.objects.remove(object);
            }
        }
        if interfaces.iter().any(|i| i == JOB) {
            self.jobs.remove(object);
        }
        if interfaces.iter().any(|i| i == DRIVE)
            && !self.volumes.values().any(|v| v.drive == object)
        {
            // Powered off by this person's Eject, after its volumes were
            // unmounted: the drive goes, with no job to say so
            let ejecting = self.jobs.values().any(|job| {
                job.ours
                    && job.operation == "drive-eject"
                    && self.drives_of(&job.objects).iter().any(|d| d == object)
            });
            if let Some(state) = self.drives.remove(object)
                && (ejecting || state.unplug.is_some())
            {
                actions.push(Action::Say(object.to_owned(), Say::CanUnplug, state.name));
            }
        }
        actions
    }

    pub fn changed(
        &mut self,
        object: &str,
        interface: &str,
        changed: Properties,
        invalidated: &[String],
        now: Instant,
    ) -> Vec<Action> {
        let Some(properties) = self
            .objects
            .get_mut(object)
            .and_then(|known| known.get_mut(interface))
        else {
            return Vec::new();
        };
        properties.extend(changed);
        for name in invalidated {
            properties.remove(name);
        }
        if interface == FILESYSTEM || interface == BLOCK {
            self.refresh(object, now)
        } else {
            Vec::new()
        }
    }

    /// The folder this person's disk is mounted on
    fn mount_of(&self, object: &str) -> Option<String> {
        let Some(Variant::Array(points)) = self.property(object, FILESYSTEM, "MountPoints") else {
            return None;
        };
        points
            .inner()
            .iter()
            .map(bytes)
            .find(|point| point.starts_with(&self.media))
    }

    /// The drive a block device is on (an encrypted one's: the drive under it)
    fn drive_of(&self, object: &str) -> Option<String> {
        match self.property(object, BLOCK, "Drive") {
            Some(Variant::ObjectPath(drive)) if drive.as_str() != "/" => {
                Some(drive.as_str().to_owned())
            }
            _ => match self.property(object, BLOCK, "CryptoBackingDevice") {
                Some(Variant::ObjectPath(under)) if under.as_str() != "/" => {
                    self.drive_of(under.as_str())
                }
                _ => None,
            },
        }
    }

    /// A block device was mounted or unmounted, maybe
    fn refresh(&mut self, object: &str, now: Instant) -> Vec<Action> {
        match (self.mount_of(object), self.volumes.contains_key(object)) {
            (Some(mount), false) => {
                if let Some(mut volume) = self.volume(object, mount) {
                    let drive = self.drives.entry(volume.drive.clone()).or_default();
                    drive.name = volume.name.clone();
                    // (mounted again: not about to be unplugged)
                    drive.unplug = None;
                    volume.calm = Some(now);
                    self.volumes.insert(object.to_owned(), volume);
                    self.tick = Some(self.tick.map_or(now + TICK, |tick| tick.min(now + TICK)));
                }
                Vec::new()
            }
            (None, true) => self.unmounted(object, now),
            _ => Vec::new(),
        }
    }

    /// The volume of a block device mounted for this person, when it is on a
    /// stick, a card or an external drive
    fn volume(&self, object: &str, mount: String) -> Option<Volume> {
        let drive = self.drive_of(object)?;
        let bus = match self.property(&drive, DRIVE, "ConnectionBus") {
            Some(Variant::Str(bus)) => bus.as_str().to_owned(),
            _ => String::new(),
        };
        let removable = matches!(
            self.property(&drive, DRIVE, "Removable"),
            Some(Variant::Bool(true))
        );
        if !(removable || bus == "usb" || bus == "sdio") {
            return None;
        }
        let text = |key| match self.property(object, BLOCK, key) {
            Some(Variant::Str(text)) => text.as_str().to_owned(),
            _ => String::new(),
        };
        let label = text("IdLabel");
        let name = if label.is_empty() {
            let size = match self.property(object, BLOCK, "Size") {
                Some(Variant::U64(size)) => *size,
                _ => 0,
            };
            fill(tr("{} Volume"), &crate::units::size(size))
        } else {
            label
        };
        let device = self
            .property(object, BLOCK, "Device")
            .map(bytes)
            .unwrap_or_default();
        Some(Volume {
            mount,
            name,
            drive,
            device: device.rsplit('/').next().unwrap_or_default().to_owned(),
            flushed: FLUSHED.contains(&text("IdType").as_str()),
            ..Volume::default()
        })
    }

    /// The name a drive's notifications give it: its first volume's
    fn name_of(&self, drive: &str, fallback: &str) -> String {
        self.drives
            .get(drive)
            .map(|state| state.name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| fallback.to_owned())
    }

    fn unmounted(&mut self, object: &str, now: Instant) -> Vec<Action> {
        let Some(volume) = self.volumes.get_mut(object) else {
            return Vec::new();
        };
        if volume.clean {
            let drive = volume.drive.clone();
            self.volumes.remove(object);
            self.free_drive(&drive, now);
        } else if volume.unmounting.is_none() {
            // Pulled out (UDisks cleans up after it), or unmounted by hand:
            // which, its disappearing tells
            volume.gone.get_or_insert(now);
        }
        Vec::new()
    }

    /// No volume of this person's left on the drive: "You can unplug" soon
    fn free_drive(&mut self, drive: &str, now: Instant) {
        if self.volumes.values().any(|v| v.drive == drive) {
            return;
        }
        if let Some(state) = self.drives.get_mut(drive) {
            state.writing = None;
            state.unplug.get_or_insert(now + SETTLE);
        }
    }

    /// The drives a job is about
    fn drives_of(&self, objects: &[String]) -> Vec<String> {
        let mut drives: Vec<String> = Vec::new();
        for object in objects {
            let drive = if object.starts_with(DRIVES) {
                Some(object.clone())
            } else {
                self.volumes
                    .get(object)
                    .map(|volume| volume.drive.clone())
                    .or_else(|| self.drive_of(object))
            };
            if let Some(drive) = drive
                && !drives.contains(&drive)
            {
                drives.push(drive);
            }
        }
        drives
    }

    fn job_started(&mut self, object: &str, now: Instant) {
        let operation = match self.property(object, JOB, "Operation") {
            Some(Variant::Str(operation)) => operation.as_str().to_owned(),
            _ => String::new(),
        };
        let objects: Vec<String> = match self.property(object, JOB, "Objects") {
            Some(Variant::Array(objects)) => objects
                .inner()
                .iter()
                .filter_map(|o| match o {
                    Variant::ObjectPath(path) => Some(path.as_str().to_owned()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        // UDisks names root for the unmounts it runs itself (all but those
        // of /etc/fstab), whoever asked: on this person's volumes, theirs
        let ours = matches!(
            self.property(object, JOB, "StartedByUID"),
            Some(Variant::U32(uid)) if *uid == self.uid || *uid == 0
        );
        for drive in self.drives_of(&objects) {
            if let Some(state) = self.drives.get_mut(&drive)
                && !EJECTING.contains(&operation.as_str())
            {
                state.unplug = None;
            }
        }
        if ours && operation == "filesystem-unmount" {
            let mut drives = Vec::new();
            for target in &objects {
                if let Some(volume) = self.volumes.get_mut(target) {
                    volume.unmounting = Some(object.to_owned());
                    volume.flush_in_unmount = volume.flushing;
                    drives.push(volume.drive.clone());
                }
            }
            for drive in drives {
                if let Some(state) = self.drives.get_mut(&drive) {
                    state.writing.get_or_insert(now + SLOW);
                }
            }
        }
        self.jobs.insert(
            object.to_owned(),
            Job {
                operation,
                objects,
                ours,
            },
        );
    }

    /// A job ended (its Completed signal)
    pub fn completed(&mut self, object: &str, success: bool, now: Instant) -> Vec<Action> {
        let Some(job) = self.jobs.remove(object) else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if !job.ours {
            return actions;
        }
        match job.operation.as_str() {
            "filesystem-unmount" => {
                for target in &job.objects {
                    let mounted = self.mount_of(target).is_some();
                    let Some(volume) = self.volumes.get_mut(target) else {
                        continue;
                    };
                    volume.unmounting = None;
                    let drive = volume.drive.clone();
                    if let Some(state) = self.drives.get_mut(&drive) {
                        state.writing = None;
                    }
                    if success {
                        volume.clean = true;
                        if !mounted {
                            self.volumes.remove(target);
                            self.free_drive(&drive, now);
                        }
                    } else if volume.flush_in_unmount && !volume.retried {
                        // Our flush had its folder open: once over, again
                        volume.flush_in_unmount = false;
                        volume.retried = true;
                        if volume.flushing {
                            volume.retry = true;
                        } else {
                            actions.push(Action::Unmount(target.clone()));
                        }
                    } else {
                        let name = self.name_of(&drive, &self.volumes[target].name);
                        actions.push(Action::Say(drive, Say::InUse, name));
                    }
                }
            }
            "drive-eject" if success => {
                for drive in self.drives_of(&job.objects) {
                    let free = !self.volumes.values().any(|v| v.drive == drive);
                    if let Some(state) = self.drives.get_mut(&drive)
                        && free
                        && state.unplug.take().is_some()
                    {
                        actions.push(Action::Say(
                            drive.clone(),
                            Say::CanUnplug,
                            state.name.clone(),
                        ));
                    }
                }
            }
            _ => {}
        }
        actions
    }

    /// A flush ended
    pub fn flushed(&mut self, object: &str) -> Vec<Action> {
        match self.volumes.get_mut(object) {
            Some(volume) => {
                volume.flushing = false;
                if std::mem::take(&mut volume.retry) {
                    vec![Action::Unmount(object.to_owned())]
                } else {
                    Vec::new()
                }
            }
            None => Vec::new(),
        }
    }

    /// The next look: every TICK while a stick was mounted or written to
    /// within QUIET, or waits for its flush. Every QUIET_TICK otherwise
    fn next_tick(&self, now: Instant) -> Option<Instant> {
        if self.volumes.is_empty() {
            return None;
        }
        let lively = self.volumes.values().any(|volume| {
            volume.wanted
                || volume.flushing
                || volume
                    .calm
                    .is_none_or(|calm| now.saturating_duration_since(calm) < QUIET)
        });
        Some(now + if lively { TICK } else { QUIET_TICK })
    }

    pub fn deadline(&self) -> Option<Instant> {
        let gone = self
            .volumes
            .values()
            .filter_map(|v| v.gone)
            .map(|gone| gone + GONE);
        let drives = self
            .drives
            .values()
            .flat_map(|state| [state.writing, state.unplug])
            .flatten();
        let tick = self.tick.filter(|_| !self.volumes.is_empty());
        tick.into_iter().chain(gone).chain(drives).min()
    }

    /// What is due: the volumes looked at, flushed. The notifications waiting
    pub fn due(&mut self, now: Instant, read: &dyn Fn(&Volume) -> Reading) -> Vec<Action> {
        let mut actions = Vec::new();
        if self.tick.is_some_and(|tick| tick <= now) {
            for (object, volume) in &mut self.volumes {
                if volume.unmounting.is_some() || volume.gone.is_some() {
                    continue;
                }
                let reading = read(volume);
                let first = volume.written.is_none() && volume.free.is_none();
                if !first && (reading.written != volume.written || reading.free != volume.free) {
                    volume.active = Some(now);
                    volume.calm = Some(now);
                    volume.wanted = true;
                }
                volume.written = reading.written;
                volume.free = reading.free;
                if volume.wanted && volume.flushed && !volume.flushing {
                    volume.wanted = false;
                    volume.flushing = true;
                    actions.push(Action::Flush(object.clone(), volume.mount.clone()));
                }
            }
            self.tick = self.next_tick(now);
        }
        // Unmounted by hand: it stayed, so it was not pulled out
        self.volumes
            .retain(|_, volume| volume.gone.is_none_or(|gone| now < gone + GONE));
        let busy: Vec<String> = self
            .volumes
            .values()
            .filter(|v| v.unmounting.is_some())
            .map(|v| v.drive.clone())
            .collect();
        for (drive, state) in &mut self.drives {
            if state.writing.is_some_and(|due| due <= now) {
                state.writing = None;
                if busy.contains(drive) {
                    actions.push(Action::Say(drive.clone(), Say::Writing, state.name.clone()));
                }
            }
            if state.unplug.is_some_and(|due| due <= now) {
                state.unplug = None;
                actions.push(Action::Say(
                    drive.clone(),
                    Say::CanUnplug,
                    state.name.clone(),
                ));
            }
        }
        actions
    }
}

/// Whether a volume pulled out was being written to: a flush under way, a
/// write seen lately, or its free space changed since the last look
fn recent(volume: &Volume, now: Instant, last: Reading) -> bool {
    volume.flushing
        || volume.unmounting.is_some()
        || volume
            .active
            .is_some_and(|active| now.duration_since(active) <= RECENT)
        || (last.free.is_some()
            && volume.free.is_some()
            && last.free.map(|(size, _)| size) == volume.free.map(|(size, _)| size)
            && last.free != volume.free)
}

/// A byte string of UDisks' (a path, a device), without its final zero
fn bytes(value: &Variant<'_>) -> String {
    let Variant::Array(array) = value else {
        return String::new();
    };
    let bytes: Vec<u8> = array
        .inner()
        .iter()
        .filter_map(|byte| match byte {
            Variant::U8(byte) => Some(*byte),
            _ => None,
        })
        .take_while(|&byte| byte != 0)
        .collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// What a volume's device wrote and how much room its file system has
fn read(volume: &Volume) -> Reading {
    let written = std::fs::read_to_string(format!("/sys/class/block/{}/stat", volume.device))
        .ok()
        .and_then(|stat| stat.split_whitespace().nth(6).and_then(|n| n.parse().ok()));
    let free = rustix::fs::statvfs(volume.mount.as_str())
        .ok()
        .map(|stat| (stat.f_blocks, stat.f_bfree));
    Reading { written, free }
}

/// The disks on the system bus, and what is said about them
pub struct Usb {
    system: Connection,
    disks: Disks,
    /// Each drive's notification, replaced by the next one about it
    shown: HashMap<String, u32>,
}

impl Usb {
    pub async fn new(system: Connection) -> zbus::Result<Usb> {
        let uid = rustix::process::getuid().as_raw();
        let user = std::env::var("USER").unwrap_or_default();
        let mut usb = Usb {
            system,
            disks: Disks::new(uid, &user),
            shown: HashMap::new(),
        };
        let reply = usb
            .system
            .call_method(
                Some(UDISKS),
                "/org/freedesktop/UDisks2",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .await?;
        let objects: HashMap<OwnedObjectPath, Interfaces> = reply.body().deserialize()?;
        usb.disks.load(
            objects
                .into_iter()
                .map(|(path, interfaces)| (path.as_str().to_owned(), interfaces))
                .collect(),
            Instant::now(),
        );
        Ok(usb)
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.disks.deadline()
    }

    pub async fn message(&mut self, message: &Message, notices: &Notices) {
        let (path, interface, member) = header(message);
        let now = Instant::now();
        let body = message.body();
        let actions = match (interface.as_str(), member.as_str()) {
            ("org.freedesktop.DBus.ObjectManager", "InterfacesAdded") => {
                match body.deserialize::<(OwnedObjectPath, Interfaces)>() {
                    Ok((object, interfaces)) => self.disks.added(object.as_str(), interfaces, now),
                    Err(_) => return,
                }
            }
            ("org.freedesktop.DBus.ObjectManager", "InterfacesRemoved") => {
                match body.deserialize::<(OwnedObjectPath, Vec<String>)>() {
                    Ok((object, interfaces)) => {
                        self.disks.removed(object.as_str(), &interfaces, now, &read)
                    }
                    Err(_) => return,
                }
            }
            ("org.freedesktop.DBus.Properties", "PropertiesChanged") => {
                match body.deserialize::<(String, Properties, Vec<String>)>() {
                    Ok((interface, changed, invalidated)) => {
                        self.disks
                            .changed(&path, &interface, changed, &invalidated, now)
                    }
                    Err(_) => return,
                }
            }
            (JOB, "Completed") => match body.deserialize::<(bool, String)>() {
                Ok((success, _)) => self.disks.completed(&path, success, now),
                Err(_) => return,
            },
            _ => return,
        };
        self.act(actions, notices, None).await;
    }

    pub async fn flushed(&mut self, object: String, notices: &Notices) {
        let actions = self.disks.flushed(&object);
        self.act(actions, notices, None).await;
    }

    pub async fn due(&mut self, notices: &Notices, flushes: &UnboundedSender<String>) {
        let actions = self.disks.due(Instant::now(), &read);
        self.act(actions, notices, Some(flushes)).await;
    }

    async fn act(
        &mut self,
        actions: Vec<Action>,
        notices: &Notices,
        flushes: Option<&UnboundedSender<String>>,
    ) {
        for action in actions {
            match action {
                Action::Say(drive, say, name) => {
                    let (title, body) = said(say, &name);
                    let id = notices
                        .show(&Notice {
                            app: SYSTEM,
                            icon: ICON,
                            title: &title,
                            body,
                            button: None,
                            replaces: self.shown.get(&drive).copied().unwrap_or(0),
                            desktop_entry: None,
                        })
                        .await;
                    if id != 0 {
                        self.shown.insert(drive, id);
                    }
                }
                Action::Flush(object, mount) => {
                    let Some(flushes) = flushes.cloned() else {
                        let _ = self.disks.flushed(&object);
                        continue;
                    };
                    // The folder is open for the time of the flush only:
                    // open, it would keep the stick from being unmounted
                    tokio::task::spawn_blocking(move || {
                        let flushed = std::fs::File::open(&mount)
                            .and_then(|folder| rustix::fs::syncfs(&folder).map_err(Into::into));
                        if let Err(error) = flushed {
                            eprintln!("{mount}: {error}");
                        }
                        let _ = flushes.send(object);
                    });
                }
                Action::Unmount(object) => {
                    let system = self.system.clone();
                    tokio::spawn(async move {
                        let options: HashMap<&str, Variant<'_>> = HashMap::new();
                        let unmounted = system
                            .call_method(
                                Some(UDISKS),
                                object.as_str(),
                                Some(FILESYSTEM),
                                "Unmount",
                                &(options,),
                            )
                            .await;
                        if let Err(error) = unmounted {
                            eprintln!("{object}: {error}");
                        }
                    });
                }
            }
        }
    }
}

/// A notification's title and text
fn said(say: Say, name: &str) -> (String, &'static str) {
    match say {
        Say::Writing => (
            fill(tr("Writing to “{}”…"), name),
            tr("Don’t unplug it yet."),
        ),
        Say::CanUnplug => (
            fill(tr("You can unplug “{}”"), name),
            tr("Everything copied to it is saved."),
        ),
        Say::InUse => (
            fill(tr("“{}” is still in use"), name),
            tr("Close the files and apps that use it, then eject it again."),
        ),
        Say::TooEarly => (
            fill(tr("“{}” was unplugged too early"), name),
            tr(
                "Files copied to it just before may be incomplete. Next time, eject it in Files first.",
            ),
        ),
    }
}

#[cfg(test)]
#[path = "watch_usb_tests.rs"]
mod tests;
