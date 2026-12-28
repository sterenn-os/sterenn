// The way back from the pages that a tool opens in place of its own, in both
// views of Control Center, used as a person does (use_check.rs)

use super::*;
use cosmic::iced::keyboard::{Modifiers, key::Named};
use use_check::{Person, gives, on_a_new_account};

/// A phone linked with KDE Connect, as busctl shows it, and a tablet nearby,
/// where the file `tablet` says how linking it stands (2: it asks to be)
pub(super) const A_PHONE: &str = r#"tablet="$ROOT/tablet"
case "$*" in
    *announcedName) echo '{"data":["Office"]}' ;;
    *deviceNames*) echo '{"data":[{"a1":"Pixel","b2":"Tab"}]}' ;;
    *type) echo '{"data":"smartphone"}' ;;
    *isReachable) echo '{"data":true}' ;;
    */b2\ *pairState) echo "{\"data\":$(cat "$tablet" 2>/dev/null || echo 0)}" ;;
    */b2\ *requestPairing) echo 1 > "$tablet"; echo '{"data":[]}' ;;
    */b2\ *cancelPairing) rm -f "$tablet"; echo '{"data":[]}' ;;
    *verificationKey) echo '{"data":"4F9A"}' ;;
    *pairState) echo '{"data":3}' ;;
    *charge) echo '{"data":80}' ;;
    *) echo '{"data":[false]}' ;;
esac"#;

/// From `tool`'s page, `opens_it` opens the page that says `says`. The link
/// above its title, Escape and Alt + Left each lead back to the tool. The
/// tool's own link then leads out of it, to `above`
fn leads_back(tool: Tool, opens_it: &str, says: &str, above: [&str; 2]) {
    let ways: [fn(&mut Person<App>, &str); 3] = [
        |lea, tool| lea.clicks(tool),
        |lea, _| lea.presses(Named::Escape),
        |lea, _| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
    ];
    for (tiles, above) in [false, true].into_iter().zip(above) {
        let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
        lea.is_answered(Message::Tiles(tiles));
        lea.is_answered(Message::Open(Some(tool)));
        for way in ways {
            lea.clicks(opens_it);
            lea.sees(says);
            way(&mut lea, tool.title());
            lea.sees(opens_it);
            assert!(!lea.shows(says), "{says}, tiles: {tiles}");
        }
        lea.clicks(above);
        lea.until(|lea| lea.window.app.tool.is_none());
    }
}

#[test]
fn the_backups_pages_lead_back() {
    let test = "way_back_use_tests::the_backups_pages_lead_back";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let above = ["The essentials", "Control Center"];
        leads_back(Tool::Backup, "Set up", "Who is backed up", above);
        backup_use_tests::backed_up(host);
        leads_back(Tool::Backup, "Get back…", "Whose?", above);
    });
}

/// Opened from the row of The essentials: the set-up is one level under
/// Protect your files, there too
#[test]
fn the_set_up_opened_at_once_leads_back() {
    let test = "way_back_use_tests::the_set_up_opened_at_once_leads_back";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "id", "echo lea wheel");
        let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
        lea.clicks_in("Protect your files", "Set up");
        lea.sees("Who is backed up");
        lea.clicks("Protect your files");
        lea.sees("The family’s files are only on this computer.");
        assert!(!lea.shows("Who is backed up"));
    });
}

#[test]
fn another_phone_leads_back() {
    let test = "way_back_use_tests::another_phone_leads_back";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "busctl", A_PHONE);
        leads_back(Tool::Phone, "Add…", "Which phone?", ["Devices"; 2]);
    });
}

/// Escape and Alt + Left on a question about linking a phone say no to it,
/// as its button does, and "Another phone" stays under it
#[test]
fn a_phone_that_asks_is_refused() {
    let test = "way_back_use_tests::a_phone_that_asks_is_refused";
    on_a_new_account(test, |host| {
        i18n::init(&i18n::TOOLS);
        use_check::gives_all(host);
        gives(host, "busctl", A_PHONE);
        let refused = || {
            let refused = |call: &&String| call.ends_with("cancelPairing");
            host.calls().iter().filter(refused).count()
        };
        let mut lea = Person::<App>::opens(tools_start::Start::default(), SIZE);
        lea.is_answered(Message::Open(Some(Tool::Phone)));
        lea.clicks("Add…");
        lea.clicks("Android");
        let ways: [fn(&mut Person<App>); 3] = [
            |lea| lea.clicks("Refuse"),
            |lea| lea.presses(Named::Escape),
            |lea| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ];
        for (nth, way) in ways.into_iter().enumerate() {
            host.write("/tablet", "2");
            lea.sees("“Tab” asks to be linked");
            way(&mut lea);
            lea.until(|_| refused() == nth + 1);
            assert!(!lea.shows("“Tab” asks to be linked"));
            lea.sees("Which phone?");
        }
        // Asked from here: the phone could still say yes
        lea.clicks("Link…");
        lea.sees("Link “Tab”");
        lea.presses(Named::Escape);
        lea.until(|_| refused() == 4);
        lea.sees("Which phone?");
    });
}
