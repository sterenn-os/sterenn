// Control Center, Protect your files: the set-up, on one page (a form,
// Cancel and its main button at its foot): where the copies go, who is in
// them (everyone at first, "Choose…" opens the list) and a password (on at
// first). The list of who is in the copy is a dialog, which "Change…" on
// the page opens too.

use super::*;
use cosmic::widget::settings;

pub const TEXTS: &[&str] = &[
    "Set up the backup",
    "Everything is chosen for you: check, then start the first copy.",
    "Where the copies go",
    "Plug in a USB drive",
    "An external drive or a large key. Nothing on it is erased.",
    "Plugged in by USB",
    "{} free of {}",
    "What it holds stays where it is.",
    "Who is backed up",
    "The whole family",
    "Part of the family",
    "Choose…",
    "Protection",
    "Protect with a password",
    "Recommended: no one else can read the copies.",
    "Password",
    "Once more",
    "Write it down safely: you need it to get your files back.",
    "The backup keeps its password.",
    "Start the first copy",
    "Getting the drive ready…",
    "Waiting for a USB drive.",
    "Choose a drive.",
    "Type a password.",
    "The two passwords are not the same.",
    "Not enough room on this drive: the first copy needs {}.",
    "This drive already holds a family backup with another password.",
    "The drive was unplugged.",
    "Its format cannot hold the copies. To use it, format it in Disks: this erases what it holds.",
    "Opened at every startup by Other disks: choose another drive.",
    "Who is backed up?",
    "Documents, photos, settings and game saves of each account. Not the games, the rest of the Games folder, virtual machines or the trash.",
    "Family folder",
    "Done",
    "Cancel",
];

/// File systems a copy can go on (not an encrypted one, which needs its
/// own password first, nor a CD image)
const FILE_SYSTEMS: &[&str] = &[
    "ext4", "ext3", "ext2", "exfat", "vfat", "ntfs", "ntfs3", "btrfs", "xfs", "f2fs",
];

/// A USB drive the copies can go to, or one plugged in that cannot hold
/// them, and why
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Its file system's id (/dev/disk/by-uuid)
    id: String,
    name: String,
    size: u64,
    /// Known when it is open in Files
    free: Option<u64>,
    refused: Option<Refused>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// No format Linux reads and writes (a new drive, a Mac's)
    Format,
    /// Opened at every startup elsewhere than where Files opens drives
    Startup,
}

impl Drive {
    fn usable(&self) -> bool {
        self.refused.is_none()
    }
}

/// EFI system partitions (GPT, MBR): a drive's, never the place for copies
const EFI: &[&str] = &["c12a7328-f81f-11d2-ba4b-00a0c93ec93b", "0xef"];

/// The USB drives plugged in, as lsblk lists them
fn drives() -> Vec<Drive> {
    let output = std::process::Command::new("lsblk")
        .args([
            "--json",
            "--bytes",
            "--output",
            "NAME,TYPE,TRAN,HOTPLUG,UUID,FSTYPE,LABEL,SIZE,FSAVAIL,VENDOR,MODEL,PARTTYPE,MOUNTPOINTS",
        ])
        .stderr(std::process::Stdio::null())
        .output();
    output.map_or_else(
        |_| Vec::new(),
        |output| parse_drives(&String::from_utf8_lossy(&output.stdout)),
    )
}

pub(super) fn parse_drives(json: &str) -> Vec<Drive> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(json) else {
        return Vec::new();
    };
    let text = |value: &serde_json::Value, key: &str| {
        value[key].as_str().unwrap_or_default().trim().to_owned()
    };
    let mut drives = Vec::new();
    for disk in value["blockdevices"].as_array().into_iter().flatten() {
        let usb = text(disk, "tran") == "usb" || disk["hotplug"].as_bool() == Some(true);
        if text(disk, "type") != "disk" || !usb {
            continue;
        }
        let model = [text(disk, "vendor"), text(disk, "model")]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        // A drive formatted whole, or its partitions
        let parts = disk["children"].as_array().cloned().unwrap_or_default();
        let found = drives.len();
        for part in std::iter::once(disk).chain(parts.iter()) {
            let id = text(part, "uuid");
            if !FILE_SYSTEMS.contains(&text(part, "fstype").as_str())
                || !status::backup_files::valid_disk(&id)
                || EFI.contains(&text(part, "parttype").to_lowercase().as_str())
            {
                continue;
            }
            // (Files opens drives under /run/media, elsewhere, the system did)
            let startup = part["mountpoints"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|point| point.as_str())
                .any(|point| !point.starts_with("/run/media/"));
            let label = text(part, "label");
            drives.push(Drive {
                id,
                name: if label.is_empty() {
                    model.clone()
                } else {
                    label
                },
                size: part["size"].as_u64().unwrap_or_default(),
                free: part["fsavail"].as_u64(),
                refused: startup.then_some(Refused::Startup),
            });
        }
        // (nothing on it the copies can go to: said, with what to do)
        if drives.len() == found {
            drives.push(Drive {
                id: String::new(),
                name: model.clone(),
                size: disk["size"].as_u64().unwrap_or_default(),
                free: None,
                refused: Some(Refused::Format),
            });
        }
    }
    // (the drives that can hold the copies first)
    drives.sort_by_key(|drive| !drive.usable());
    drives
}

/// The drives, read in the background (the form reads them again while it
/// shows: a drive plugged in shows up)
pub fn read_drives() -> Task<Message> {
    Task::perform(
        async {
            tokio::task::spawn_blocking(drives)
                .await
                .unwrap_or_default()
        },
        |drives| cosmic::Action::App(Message::Drives(drives)),
    )
}

#[derive(Clone, Debug)]
pub enum Message {
    Drives(Vec<Drive>),
    Drive(String),
    Protected(bool),
    Password(String),
    Again(String),
    /// Shows or hides the password
    Show,
    Choose,
    Start,
}

pub struct Form {
    drives: Option<Vec<Drive>>,
    drive: Option<String>,
    /// The drive chosen before (another drive: the same choices)
    before: Option<String>,
    left_out: Vec<String>,
    family: bool,
    protected: bool,
    /// Set up already with a password: it stays, no field to type it
    keeps: bool,
    password: String,
    again: String,
    hidden: bool,
    pub starting: bool,
    drive_error: Option<String>,
    password_error: Option<String>,
}

impl Form {
    /// Everyone and a password at first. What was chosen when it is set up
    /// already (another drive)
    pub fn new(config: Option<&Config>) -> Self {
        Form {
            drives: None,
            drive: None,
            before: config.map(|config| config.disk.clone()),
            left_out: config
                .map(|config| config.left_out.clone())
                .unwrap_or_default(),
            family: config.is_none_or(|config| config.family),
            protected: config.is_none_or(|config| config.protected),
            keeps: config.is_some_and(|config| config.protected),
            password: String::new(),
            again: String::new(),
            hidden: true,
            starting: false,
            drive_error: None,
            password_error: None,
        }
    }
}

/// Who is in the copy, being chosen in the dialog: for the form, or for
/// the copy itself
#[derive(Clone, Debug)]
pub struct Who {
    left_out: Vec<String>,
    family: bool,
    form: bool,
}

impl Who {
    pub fn new(config: Option<&Config>, form: bool) -> Self {
        Who {
            left_out: config
                .map(|config| config.left_out.clone())
                .unwrap_or_default(),
            family: config.is_none_or(|config| config.family),
            form,
        }
    }
}

#[derive(Clone, Debug)]
pub enum WhoMessage {
    Person(String),
    Family,
    Done,
    Cancel,
}

impl Page {
    pub(super) fn form_update(&mut self, message: Message) -> Task<super::Message> {
        let View::SetUp(form) = &mut self.view else {
            return Task::none();
        };
        match message {
            Message::Drives(drives) => {
                let known = |id: &Option<String>| {
                    id.as_ref()
                        .filter(|id| {
                            drives
                                .iter()
                                .any(|drive| drive.usable() && drive.id == **id)
                        })
                        .cloned()
                };
                // (one drive, or the one chosen before: picked)
                let usable: Vec<&Drive> = drives.iter().filter(|drive| drive.usable()).collect();
                form.drive = known(&form.drive)
                    .or_else(|| known(&form.before))
                    .or_else(|| (usable.len() == 1).then(|| usable[0].id.clone()));
                form.drives = Some(drives);
            }
            Message::Drive(id) => {
                form.drive = Some(id);
                form.drive_error = None;
            }
            Message::Protected(on) => form.protected = on,
            Message::Password(typed) => {
                form.password = typed;
                form.password_error = None;
            }
            Message::Again(typed) => {
                form.again = typed;
                form.password_error = None;
            }
            Message::Show => form.hidden = !form.hidden,
            Message::Choose => {
                self.who = Some(Who {
                    left_out: form.left_out.clone(),
                    family: form.family,
                    form: true,
                });
                return self.measure();
            }
            // (Enter in the password's field asks too)
            Message::Start if form.starting => {}
            Message::Start => {
                let (Some(drive), None) = (form.drive.clone(), missing(form)) else {
                    return Task::none();
                };
                form.starting = true;
                form.drive_error = None;
                form.password_error = None;
                let mut args = words(&["set-up", &drive]);
                args.push(
                    if form.protected {
                        "password"
                    } else {
                        "no-password"
                    }
                    .to_owned(),
                );
                args.push(if form.family { "family" } else { "no-family" }.to_owned());
                args.extend(form.left_out.iter().cloned());
                // (kept: the helper takes the one it has)
                let input = (form.protected && !form.keeps).then(|| form.password.clone());
                return self.ask(
                    Asked::SetUp,
                    super::Message::Form(Message::Start),
                    args,
                    input,
                );
            }
        }
        Task::none()
    }

    /// The set-up's answer: the page of the backup, or what to change
    pub(super) fn set_up_answered(&mut self, answer: &Answer) -> Task<super::Message> {
        let View::SetUp(form) = &mut self.view else {
            return Task::none();
        };
        form.starting = false;
        let refused = match answer.code {
            Some(0) => {
                self.view = View::Status;
                // (the page waits for the new settings: it said Not set up)
                self.read = false;
                return self.read();
            }
            Some(NO_ROOM) => {
                let needed: u64 = answer.out.trim().parse().unwrap_or_default();
                form.drive_error.insert(fill(
                    tr("Not enough room on this drive: the first copy needs {}."),
                    &crate::units::size(needed),
                ))
            }
            Some(OTHER_PASSWORD) => {
                // (the drive's own password, typed this time)
                form.keeps = false;
                form.password_error.insert(
                    tr("This drive already holds a family backup with another password.")
                        .to_owned(),
                )
            }
            Some(NOT_PLUGGED) => form
                .drive_error
                .insert(tr("The drive was unplugged.").to_owned()),
            _ => {
                self.failed = Some(Failed::new(
                    tr("Start the first copy"),
                    failure::local(&answer.error),
                    super::Message::Form(Message::Start),
                ));
                return Task::none();
            }
        };
        self.refused = Some(refused.clone());
        Task::none()
    }

    pub(super) fn who_update(&mut self, message: WhoMessage) -> Task<super::Message> {
        let Some(who) = &mut self.who else {
            return Task::none();
        };
        match message {
            WhoMessage::Person(login) => {
                if let Some(at) = who.left_out.iter().position(|out| *out == login) {
                    who.left_out.remove(at);
                } else {
                    who.left_out.push(login);
                }
            }
            WhoMessage::Family => who.family = !who.family,
            WhoMessage::Cancel => self.who = None,
            WhoMessage::Done => {
                let Some(who) = self.who.take() else {
                    return Task::none();
                };
                if who.form {
                    if let View::SetUp(form) = &mut self.view {
                        form.left_out = who.left_out;
                        form.family = who.family;
                    }
                    return Task::none();
                }
                let mut args = words(&["who", if who.family { "family" } else { "no-family" }]);
                args.extend(who.left_out);
                return self.ask(Asked::Who, super::Message::ChangeWho, args, None);
            }
        }
        Task::none()
    }

    /// The set-up's title and what it says under it
    pub(super) fn form_heading() -> (&'static str, &'static str) {
        (
            "Set up the backup",
            "Everything is chosen for you: check, then start the first copy.",
        )
    }

    pub(super) fn form_view<'a>(&'a self, form: &'a Form) -> Element<'a, super::Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_s, ..
        } = theme::spacing();
        let drive_icon = || common::state_icon("drive-harddisk-usb-symbolic", false);
        let mut drives = settings::section();
        match form.drives.as_deref() {
            // (not read yet: an empty card, as high as one drive)
            None => drives = drives.add(settings::item_row(vec![drive_icon()])),
            Some([]) => {
                drives = drives.add(
                    settings::item_row(vec![
                        drive_icon(),
                        common::label(
                            tr("Plug in a USB drive"),
                            tr("An external drive or a large key. Nothing on it is erased.")
                                .to_owned(),
                        ),
                        crate::overview::spinner(),
                    ])
                    .spacing(space_s),
                );
            }
            Some(list) => {
                let picked = list
                    .iter()
                    .position(|drive| drive.usable() && Some(&drive.id) == form.drive.as_ref());
                let usable = list.iter().filter(|drive| drive.usable()).count();
                for (n, drive) in list.iter().enumerate() {
                    if let Some(refused) = drive.refused {
                        let why = match refused {
                            Refused::Format => tr(
                                "Its format cannot hold the copies. To use it, format it in Disks: this erases what it holds.",
                            ),
                            Refused::Startup => {
                                tr("Opened at every startup by Other disks: choose another drive.")
                            }
                        };
                        // grayed: it cannot be picked
                        let faded =
                            crate::style::symbol("drive-harddisk-usb-symbolic", 24).opacity(0.72);
                        drives = drives.add(
                            settings::item_row(vec![
                                faded.into(),
                                common::two_lines(
                                    crate::style::dim_title(drive.name.clone()).into(),
                                    format!("{} · {why}", crate::units::size(drive.size)),
                                ),
                            ])
                            .spacing(space_s),
                        );
                        continue;
                    }
                    let size = match drive.free {
                        Some(free) => fill(
                            &fill(tr("{} free of {}"), &crate::units::size(free)),
                            &crate::units::size(drive.size),
                        ),
                        None => crate::units::size(drive.size),
                    };
                    let caption = format!(
                        "{} · {}. {}",
                        tr("Plugged in by USB"),
                        size,
                        tr("What it holds stays where it is.")
                    );
                    let mut items = vec![
                        drive_icon(),
                        common::two_lines(common::row_title(drive.name.clone()).into(), caption),
                    ];
                    if usable == 1 {
                        drives = drives.add(settings::item_row(items).spacing(space_s));
                        continue;
                    }
                    let pick = Message::Drive(drive.id.clone());
                    items.push(widget::radio("", n, picked, |_| pick.clone()).into());
                    drives = drives.add(common::switch_row(
                        settings::item_row(items).spacing(space_s),
                        drive.name.clone(),
                        Some(Message::Drive(drive.id.clone())),
                    ));
                }
            }
        }
        let whole = form.left_out.is_empty() && (form.family || !family_folder());
        let who = settings::section().add(
            settings::item_row(vec![
                common::state_icon("system-users-symbolic", false),
                common::label(
                    tr(if whole {
                        "The whole family"
                    } else {
                        "Part of the family"
                    }),
                    self.who_line(&form.left_out, form.family),
                ),
                widget::button::standard(tr("Choose…"))
                    .on_press_maybe((!form.starting).then_some(Message::Choose))
                    .into(),
            ])
            .spacing(space_s),
        );
        let protect_title = tr("Protect with a password");
        let mut protection = settings::section().add(common::switch_row(
            settings::item_row(vec![
                common::label(
                    protect_title,
                    tr("Recommended: no one else can read the copies.").to_owned(),
                ),
                widget::toggler(form.protected)
                    .on_toggle(Message::Protected)
                    .into(),
            ])
            .spacing(space_s),
            protect_title,
            Some(Message::Protected(!form.protected)),
        ));
        let typing = form.protected && !form.keeps;
        if typing {
            let field = |title: &'static str, typed: &'a str, on_input: fn(String) -> Message| {
                settings::item_row(vec![
                    common::row_title(tr(title)).width(Length::Fill).into(),
                    widget::secure_input("", typed, Some(Message::Show), form.hidden)
                        .on_input(on_input)
                        .on_submit(|_| Message::Start)
                        .width(Length::Fixed(280.0))
                        .into(),
                ])
                .spacing(space_s)
            };
            protection = protection
                .add(field("Password", &form.password, Message::Password))
                .add(field("Once more", &form.again, Message::Again));
        }
        let note = match (form.protected, form.keeps) {
            (true, false) => Some(tr(
                "Write it down safely: you need it to get your files back.",
            )),
            (true, true) => Some(tr("The backup keeps its password.")),
            _ => None,
        };
        let protection = widget::column::with_capacity(2)
            .spacing(space_xxs)
            .push(style::with_field_error(
                protection,
                form.password_error.as_deref(),
            ))
            .push_maybe(note.map(|note| dim_caption(note).wrapping(Wrapping::Word)));
        let body: Element<'a, Message> = widget::column::with_capacity(3)
            .spacing(space_s)
            .push(view::heading(
                tr("Where the copies go"),
                style::with_field_error(drives, form.drive_error.as_deref()),
            ))
            .push(view::heading(tr("Who is backed up"), who))
            .push(view::heading(tr("Protection"), protection))
            .into();
        body.map(super::Message::Form)
    }

    /// Cancel, and Start the first copy, with what it waits for
    pub(super) fn form_foot<'a>(&'a self, form: &'a Form) -> Element<'a, super::Message> {
        let waiting = if form.starting {
            Some(tr("Getting the drive ready…"))
        } else {
            missing(form)
        };
        let start = widget::button::suggested(tr("Start the first copy")).on_press_maybe(
            (waiting.is_none() && !form.starting).then_some(super::Message::Form(Message::Start)),
        );
        widget::row::with_capacity(4)
            .spacing(theme::spacing().space_s)
            .align_y(Alignment::Center)
            .push_maybe(form.starting.then(crate::overview::spinner))
            .push(dim_caption(waiting.unwrap_or_default()).width(Length::Fill))
            .push(
                widget::button::standard(tr("Cancel"))
                    .on_press_maybe((!form.starting).then_some(super::Message::Cancel)),
            )
            .push(common::admin_only(start.into()))
            .into()
    }

    /// The list of who is in the copy, with the size of each
    pub(super) fn who_dialog<'a>(&'a self, who: &'a Who) -> Element<'a, super::Message> {
        let space_s = theme::spacing().space_s;
        let size = |key: &str| {
            self.sizes
                .as_ref()
                .and_then(|sizes| sizes.get(key))
                .map(|size| crate::units::size(*size))
                .unwrap_or_default()
        };
        let row = |picture: Element<'a, WhoMessage>,
                   name: String,
                   key: &str,
                   ticked: bool,
                   flip: WhoMessage| {
            common::switch_row(
                settings::item_row(vec![
                    picture,
                    common::row_title(name.clone()).width(Length::Fill).into(),
                    dim_caption(size(key)).into(),
                    widget::checkbox(ticked)
                        .on_toggle({
                            let flip = flip.clone();
                            move |_| flip.clone()
                        })
                        .into(),
                ])
                .spacing(space_s),
                name,
                Some(flip),
            )
        };
        let mut list = settings::section();
        for person in &self.people {
            let picture: Element<'a, WhoMessage> = match &person.picture {
                Some(handle) => widget::image(handle.clone()).width(40).height(40).into(),
                None => common::symbol("avatar-default-symbolic", 40).into(),
            };
            list = list.add(row(
                picture,
                person.name.clone(),
                &person.login,
                !who.left_out.contains(&person.login),
                WhoMessage::Person(person.login.clone()),
            ));
        }
        if family_folder() {
            list = list.add(row(
                common::tool_icon("folder-publicshare-symbolic", 32),
                tr("Family folder").to_owned(),
                FAMILY,
                who.family,
                WhoMessage::Family,
            ));
        }
        let anyone = who.family && family_folder()
            || self
                .people
                .iter()
                .any(|person| !who.left_out.contains(&person.login));
        let dialog: Element<'a, WhoMessage> = widget::dialog()
            .title(tr("Who is backed up?"))
            .body(tr("Documents, photos, settings and game saves of each account. Not the games, the rest of the Games folder, virtual machines or the trash."))
            .control(list)
            .primary_action(
                widget::button::suggested(tr("Done")).on_press_maybe(anyone.then_some(WhoMessage::Done)),
            )
            .secondary_action(widget::button::standard(tr("Cancel")).on_press(WhoMessage::Cancel))
            .into();
        dialog.map(super::Message::Who)
    }
}

/// What Start the first copy still waits for (None: nothing)
fn missing(form: &Form) -> Option<&'static str> {
    let drives = form.drives.as_deref().unwrap_or_default();
    if !drives.iter().any(Drive::usable) {
        return Some(tr("Waiting for a USB drive."));
    }
    if form.drive.is_none() {
        return Some(tr("Choose a drive."));
    }
    if form.protected && !form.keeps {
        if form.password.is_empty() {
            return Some(tr("Type a password."));
        }
        if form.password != form.again {
            return Some(tr("The two passwords are not the same."));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_usb_drives() {
        let json = r#"{"blockdevices": [
            {"name":"nvme0n1","type":"disk","tran":"nvme","hotplug":false,"uuid":null,"fstype":null,"label":null,"size":512110190592,"fsavail":null,"vendor":null,"model":"Samsung SSD",
             "children":[{"name":"nvme0n1p3","type":"part","tran":null,"hotplug":false,"uuid":"0a1b2c3d-1111-2222-3333-444455556666","fstype":"btrfs","label":"fedora","size":500000000000,"fsavail":200000000000,"vendor":null,"model":null}]},
            {"name":"sda","type":"disk","tran":"usb","hotplug":true,"uuid":null,"fstype":null,"label":null,"size":1000204886016,"fsavail":null,"vendor":"SanDisk ","model":"Extreme 55AE    ",
             "children":[{"name":"sda1","type":"part","tran":null,"hotplug":true,"uuid":"1B2C-3D4E","fstype":"exfat","label":"","size":1000202273280,"fsavail":870000000000,"vendor":null,"model":null},
                         {"name":"sda2","type":"part","tran":null,"hotplug":true,"uuid":"5e6f7a8b","fstype":"crypto_LUKS","label":"Safe","size":1000,"fsavail":null,"vendor":null,"model":null}]},
            {"name":"sdb","type":"disk","tran":"usb","hotplug":true,"uuid":"2F3A-4B5C","fstype":"vfat","label":"KEY","size":32000000000,"fsavail":null,"vendor":"Kingston","model":"DataTraveler"},
            {"name":"sdc","type":"disk","tran":"usb","hotplug":true,"uuid":null,"fstype":null,"label":null,"size":2000000000000,"fsavail":null,"vendor":"LaCie","model":"Rugged",
             "children":[{"name":"sdc1","type":"part","hotplug":true,"uuid":"67E3-17ED","fstype":"vfat","label":"EFI","size":209715200,"parttype":"C12A7328-F81F-11D2-BA4B-00A0C93EC93B","mountpoints":[null]},
                         {"name":"sdc2","type":"part","hotplug":true,"uuid":"9a8b7c6d-0000-1111-2222-333344445555","fstype":"apfs","label":"Mac","size":1999000000000,"mountpoints":[null]}]},
            {"name":"sdd","type":"disk","tran":"sata","hotplug":true,"uuid":"6a7b8c9d-aaaa-bbbb-cccc-ddddeeeeffff","fstype":"ext4","label":"Bay","size":4000000000000,"fsavail":null,"vendor":null,"model":"WD Red","mountpoints":["/var/mnt/Bay"]}
        ]}"#;
        let found = parse_drives(json);
        assert_eq!(
            found,
            [
                Drive {
                    id: "1B2C-3D4E".to_owned(),
                    name: "SanDisk Extreme 55AE".to_owned(),
                    size: 1_000_202_273_280,
                    free: Some(870_000_000_000),
                    refused: None,
                },
                Drive {
                    id: "2F3A-4B5C".to_owned(),
                    name: "KEY".to_owned(),
                    size: 32_000_000_000,
                    free: None,
                    refused: None,
                },
                Drive {
                    id: String::new(),
                    name: "LaCie Rugged".to_owned(),
                    size: 2_000_000_000_000,
                    free: None,
                    refused: Some(Refused::Format),
                },
                Drive {
                    id: "6a7b8c9d-aaaa-bbbb-cccc-ddddeeeeffff".to_owned(),
                    name: "Bay".to_owned(),
                    size: 4_000_000_000_000,
                    free: None,
                    refused: Some(Refused::Startup),
                },
            ]
        );
        assert!(parse_drives("not json").is_empty());
    }
}
