// What the session's watch says of sticks and cards, played with the
// signals UDisks sends: an Eject, an Eject while a file is open, a stick
// pulled out after writing to it, or long after.

use super::*;
use zbus::ObjectPath;

const STICK: &str = "/org/freedesktop/UDisks2/drives/SanDisk_Ultra_123";
const DISK: &str = "/org/freedesktop/UDisks2/drives/Samsung_SSD_970";
const PART: &str = "/org/freedesktop/UDisks2/block_devices/sdb1";
const INSIDE: &str = "/org/freedesktop/UDisks2/block_devices/nvme0n1p3";
const JOB_PATH: &str = "/org/freedesktop/UDisks2/jobs/7";
const UID: u32 = 1000;

fn owned(value: Variant<'_>) -> OwnedVariant {
    OwnedVariant::try_from(value).unwrap()
}

fn path(text: &str) -> Variant<'_> {
    Variant::from(ObjectPath::try_from(text).unwrap())
}

fn zero_ended(text: &str) -> Vec<u8> {
    let mut bytes = text.as_bytes().to_vec();
    bytes.push(0);
    bytes
}

fn drive(bus: &str, removable: bool) -> Interfaces {
    let mut drive = Properties::new();
    drive.insert("ConnectionBus".into(), owned(Variant::from(bus)));
    drive.insert("Removable".into(), owned(Variant::from(removable)));
    HashMap::from([(DRIVE.to_owned(), drive)])
}

fn block(drive: &str, label: &str, kind: &str, mounts: &[&str]) -> Interfaces {
    let mut block = Properties::new();
    block.insert("Drive".into(), owned(path(drive)));
    block.insert("IdLabel".into(), owned(Variant::from(label)));
    block.insert("IdType".into(), owned(Variant::from(kind)));
    block.insert("Size".into(), owned(Variant::from(16_000_000_000u64)));
    block.insert(
        "Device".into(),
        owned(Variant::from(zero_ended("/dev/sdb1"))),
    );
    let mut filesystem = Properties::new();
    filesystem.insert("MountPoints".into(), mount_points(mounts));
    HashMap::from([
        (BLOCK.to_owned(), block),
        (FILESYSTEM.to_owned(), filesystem),
    ])
}

fn mount_points(mounts: &[&str]) -> OwnedVariant {
    owned(Variant::from(
        mounts
            .iter()
            .map(|m| zero_ended(m))
            .collect::<Vec<Vec<u8>>>(),
    ))
}

fn job(operation: &str, object: &str, uid: u32) -> Interfaces {
    let mut job = Properties::new();
    job.insert("Operation".into(), owned(Variant::from(operation)));
    job.insert(
        "Objects".into(),
        owned(Variant::from(vec![ObjectPath::try_from(object).unwrap()])),
    );
    job.insert("StartedByUID".into(), owned(Variant::from(uid)));
    HashMap::from([(JOB.to_owned(), job)])
}

/// A stick mounted for Marie, looked at once
fn mounted(label: &str) -> (Disks, Instant) {
    let mut disks = Disks::new(UID, "marie");
    let now = Instant::now();
    disks.load(
        vec![
            (STICK.to_owned(), drive("usb", true)),
            (DISK.to_owned(), drive("", false)),
            (
                PART.to_owned(),
                block(STICK, label, "vfat", &["/run/media/marie/VACANCES"]),
            ),
            (
                INSIDE.to_owned(),
                block(DISK, "Windows", "ntfs", &["/run/media/marie/Windows"]),
            ),
        ],
        now,
    );
    (disks, now)
}

fn unmounted(disks: &mut Disks, now: Instant) -> Vec<Action> {
    let changed = HashMap::from([("MountPoints".to_owned(), mount_points(&[]))]);
    disks.changed(PART, FILESYSTEM, changed, &[], now)
}

fn reading(written: u64, free: u64) -> impl Fn(&Volume) -> Reading {
    move |_| Reading {
        written: Some(written),
        free: Some((1000, free)),
    }
}

fn say(what: Say) -> Action {
    Action::Say(STICK.to_owned(), what, "VACANCES".to_owned())
}

#[test]
fn only_sticks_and_cards() {
    let (disks, _) = mounted("VACANCES");
    assert_eq!(disks.volumes.len(), 1);
    let volume = &disks.volumes[PART];
    assert_eq!(volume.mount, "/run/media/marie/VACANCES");
    assert_eq!(volume.device, "sdb1");
    assert!(volume.flushed);
    // Another person's stick is theirs
    let mut other = Disks::new(1001, "paul");
    other.load(
        vec![
            (STICK.to_owned(), drive("usb", true)),
            (
                PART.to_owned(),
                block(STICK, "X", "vfat", &["/run/media/marie/X"]),
            ),
        ],
        Instant::now(),
    );
    assert!(other.volumes.is_empty());
}

#[test]
fn named_by_label_or_size() {
    let (disks, _) = mounted("");
    assert_eq!(disks.volumes[PART].name, "16.0\u{a0}GB Volume");
}

#[test]
fn written_then_flushed() {
    let (mut disks, start) = mounted("VACANCES");
    let first = start + TICK;
    assert!(disks.due(first, &reading(10, 500)).is_empty());
    // A file saved: its free space changed, the stick is flushed once
    let second = first + TICK;
    assert_eq!(
        disks.due(second, &reading(10, 480)),
        vec![Action::Flush(
            PART.to_owned(),
            "/run/media/marie/VACANCES".to_owned()
        )]
    );
    assert!(disks.due(second + TICK, &reading(10, 480)).is_empty());
    assert!(disks.flushed(PART).is_empty());
    // The flush wrote: once more, then nothing
    assert_eq!(disks.due(second + 2 * TICK, &reading(90, 480)).len(), 1);
    disks.flushed(PART);
    assert!(disks.due(second + 3 * TICK, &reading(90, 480)).is_empty());
}

#[test]
fn a_quiet_stick_is_looked_at_less_often() {
    let (mut disks, start) = mounted("VACANCES");
    let mut now = start + TICK;
    disks.due(now, &reading(10, 500));
    assert_eq!(disks.deadline(), Some(now + TICK));
    // A minute since it was mounted, nothing written
    while now < start + QUIET {
        now += TICK;
        assert!(disks.due(now, &reading(10, 500)).is_empty());
    }
    assert_eq!(disks.deadline(), Some(now + QUIET_TICK));
    assert!(disks.due(now + TICK, &reading(10, 480)).is_empty());
    // A file saved: seen at the next look, flushed, then every second again
    now += QUIET_TICK;
    assert_eq!(disks.due(now, &reading(10, 480)).len(), 1);
    assert_eq!(disks.deadline(), Some(now + TICK));
    disks.flushed(PART);
    now += TICK;
    assert!(disks.due(now, &reading(10, 480)).is_empty());
    assert_eq!(disks.deadline(), Some(now + TICK));
}

#[test]
fn eject_then_unplug() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    let now = start + 2 * TICK;
    disks.added(JOB_PATH, job("filesystem-unmount", PART, UID), now);
    assert!(unmounted(&mut disks, now).is_empty());
    assert!(disks.completed(JOB_PATH, true, now).is_empty());
    assert!(disks.volumes.is_empty());
    // Files ejects the drive next: said at once
    let eject = "/org/freedesktop/UDisks2/jobs/8";
    disks.added(eject, job("drive-eject", STICK, UID), now);
    assert_eq!(
        disks.completed(eject, true, now + TICK),
        vec![say(Say::CanUnplug)]
    );
    // Pulled out then: nothing more
    let removed = disks.removed(
        PART,
        &[BLOCK.to_owned(), FILESYSTEM.to_owned()],
        now,
        &reading(0, 0),
    );
    assert!(removed.is_empty());
    assert_eq!(disks.deadline(), None);
}

#[test]
fn powered_off_after_unmount() {
    let (mut disks, start) = mounted("VACANCES");
    // As UDisks starts it: as root
    disks.added(JOB_PATH, job("filesystem-unmount", PART, 0), start);
    unmounted(&mut disks, start);
    disks.completed(JOB_PATH, true, start);
    // Powered off at once (no job), before "You can unplug" was due
    let gone = disks.removed(
        PART,
        &[BLOCK.to_owned(), FILESYSTEM.to_owned()],
        start + TICK,
        &reading(0, 0),
    );
    assert!(gone.is_empty());
    assert_eq!(
        disks.removed(STICK, &[DRIVE.to_owned()], start + TICK, &reading(0, 0)),
        vec![say(Say::CanUnplug)]
    );
    assert_eq!(disks.deadline(), None);
}

#[test]
fn pulled_out_without_eject_is_not_unplugged_safely() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    let now = start + 2 * TICK;
    disks.due(now, &reading(90, 480));
    let removed = disks.removed(
        PART,
        &[BLOCK.to_owned(), FILESYSTEM.to_owned()],
        now,
        &reading(90, 480),
    );
    assert_eq!(removed, vec![say(Say::TooEarly)]);
    assert!(
        disks
            .removed(STICK, &[DRIVE.to_owned()], now, &reading(0, 0))
            .is_empty()
    );
}

#[test]
fn unmount_alone_then_unplug() {
    let (mut disks, start) = mounted("VACANCES");
    disks.added(JOB_PATH, job("filesystem-unmount", PART, UID), start);
    disks.completed(JOB_PATH, true, start);
    unmounted(&mut disks, start);
    assert_eq!(disks.deadline(), Some(start + SETTLE));
    assert_eq!(
        disks.due(start + SETTLE, &reading(0, 0)),
        vec![say(Say::CanUnplug)]
    );
}

#[test]
fn unmount_before_a_format_says_nothing() {
    let (mut disks, start) = mounted("VACANCES");
    disks.added(JOB_PATH, job("filesystem-unmount", PART, UID), start);
    disks.completed(JOB_PATH, true, start);
    unmounted(&mut disks, start);
    disks.added(
        "/org/freedesktop/UDisks2/jobs/9",
        job("format-mkfs", PART, UID),
        start + TICK,
    );
    assert!(disks.due(start + SETTLE, &reading(0, 0)).is_empty());
}

#[test]
fn slow_eject_says_writing() {
    let (mut disks, start) = mounted("VACANCES");
    disks.added(JOB_PATH, job("filesystem-unmount", PART, UID), start);
    assert_eq!(
        disks.due(start + SLOW, &reading(0, 0)),
        vec![say(Say::Writing)]
    );
    disks.completed(JOB_PATH, true, start + 3 * SLOW);
    unmounted(&mut disks, start + 3 * SLOW);
    assert_eq!(
        disks.due(start + 3 * SLOW + SETTLE, &reading(0, 0)),
        vec![say(Say::CanUnplug)]
    );
}

#[test]
fn still_in_use() {
    let (mut disks, start) = mounted("VACANCES");
    // Started as root, as UDisks does
    disks.added(JOB_PATH, job("filesystem-unmount", PART, 0), start);
    assert_eq!(
        disks.completed(JOB_PATH, false, start),
        vec![say(Say::InUse)]
    );
}

#[test]
fn our_flush_in_the_way_unmounts_again() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    assert_eq!(disks.due(start + 2 * TICK, &reading(10, 400)).len(), 1);
    disks.added(
        JOB_PATH,
        job("filesystem-unmount", PART, UID),
        start + 2 * TICK,
    );
    assert!(
        disks
            .completed(JOB_PATH, false, start + 2 * TICK)
            .is_empty()
    );
    assert_eq!(disks.flushed(PART), vec![Action::Unmount(PART.to_owned())]);
    // That one fails too: it is in use
    disks.added(
        JOB_PATH,
        job("filesystem-unmount", PART, UID),
        start + 3 * TICK,
    );
    assert_eq!(
        disks.completed(JOB_PATH, false, start + 3 * TICK),
        vec![say(Say::InUse)]
    );
}

#[test]
fn pulled_out_while_writing() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    disks.due(start + 2 * TICK, &reading(50, 500));
    disks.flushed(PART);
    // UDisks cleans the mount up, then the device goes
    let now = start + 4 * TICK;
    unmounted(&mut disks, now);
    let removed = disks.removed(PART, &[BLOCK.to_owned()], now, &reading(0, 0));
    assert_eq!(removed, vec![say(Say::TooEarly)]);
}

#[test]
fn pulled_out_right_after_a_save() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    // Saved after the last look: only its free space tells
    let removed = disks.removed(PART, &[BLOCK.to_owned()], start + TICK, &reading(10, 470));
    assert_eq!(removed, vec![say(Say::TooEarly)]);
}

#[test]
fn pulled_out_long_after() {
    let (mut disks, start) = mounted("VACANCES");
    disks.due(start + TICK, &reading(10, 500));
    disks.due(start + 2 * TICK, &reading(50, 500));
    disks.flushed(PART);
    let later = start + 2 * TICK + RECENT + TICK;
    disks.due(later, &reading(50, 500));
    assert!(
        disks
            .removed(PART, &[BLOCK.to_owned()], later, &reading(50, 500))
            .is_empty()
    );
}

#[test]
fn unmounted_by_hand_is_forgotten() {
    let (mut disks, start) = mounted("VACANCES");
    unmounted(&mut disks, start);
    disks.due(start + TICK, &reading(0, 0));
    assert_eq!(disks.volumes.len(), 1);
    disks.due(start + GONE, &reading(0, 0));
    assert!(disks.volumes.is_empty());
}

#[test]
fn texts_with_the_name() {
    assert_eq!(
        said(Say::CanUnplug, "VACANCES").0,
        "You can unplug “VACANCES”"
    );
    assert_eq!(
        said(Say::TooEarly, "VACANCES").0,
        "“VACANCES” was unplugged too early"
    );
}

#[test]
fn another_persons_unmount_says_nothing() {
    let (mut disks, start) = mounted("VACANCES");
    // Only an unmount of /etc/fstab carries the uid of who asked
    disks.added(JOB_PATH, job("filesystem-unmount", PART, UID + 1), start);
    assert!(disks.completed(JOB_PATH, false, start).is_empty());
    assert!(disks.due(start + SLOW, &reading(0, 0)).is_empty());
}
