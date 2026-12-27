// The pages that Protect your files opens in place of its own, for the test
// that lays them out (tools_fits_tests.rs)

use super::*;

fn page(view: View) -> Page {
    Page {
        family: preview().family,
        read: true,
        people: ["Marie", "Paul", "Léa", "Tom"]
            .map(|name| Person {
                login: name.to_lowercase(),
                name: name.to_owned(),
                picture: None,
            })
            .into(),
        sizes: Some(sizes("marie 48000000000\npaul 9000000000\ntom 3000000000")),
        view,
        ..Page::new()
    }
}

/// The set-up before and after a drive is plugged in, and Get files back
/// with more copies than it lists at first, a date picked
pub fn all() -> [(&'static str, Page); 3] {
    let drive = r#"{"type": "disk", "tran": "usb", "uuid": "1B2C-3D4E", "fstype": "exfat",
        "label": "SanDisk Extreme", "size": 1000204886016, "fsavail": 870000000000}"#;
    let set_up = |drives: &str| {
        let mut page = page(View::SetUp(form::Form::new(None)));
        let plugged = form::parse_drives(&format!(r#"{{"blockdevices": [{drives}]}}"#));
        let _ = page.form_update(form::Message::Drives(plugged));
        page
    };
    let mut get_back = restore::Restore::new("marie".to_owned());
    let days = (0..7).map(|day| format!("{} {day}aaa1111\n", now() - day * 86_400));
    get_back.copies = Some(Ok(copies(&days.collect::<String>())));
    let mut get_back = page(View::Restore(get_back));
    let _ = get_back.restore_update(restore::Message::Pick(1));
    [
        ("Backup, set up, no drive", set_up("")),
        ("Backup, set up", set_up(drive)),
        ("Backup, get files back", get_back),
    ]
}
