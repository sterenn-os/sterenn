// Tonight's sky, used as a person does (use_check.rs)

use super::*;
use crate::use_check::{Person, gives, gives_all, on_a_new_account};
use cosmic::iced::keyboard::{Modifiers, key::Named};
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
use sterenn_apps::host::Host;

/// The computer's clock: 0 is the real one
static CLOCK: AtomicI64 = AtomicI64::new(0);

pub fn clock() -> Option<i64> {
    Some(CLOCK.load(Relaxed)).filter(|now| *now != 0)
}

/// December 14, 2026, at seven in the evening in Paris: the Geminids are at
/// their best
const GEMINIDS: i64 = 1_797_271_200;
const DAY: i64 = 24 * 3600;

#[test]
fn everything_can_be_pressed() {
    press_check::nothing_goes_wrong::<App>(
        "use_tests::everything_can_be_pressed",
        SIZE,
        |_| i18n::init(&i18n::SKY),
        || None,
    );
}

fn told(host: &Host) -> usize {
    let told = |call: &&String| call.starts_with("notify-send ");
    host.calls().iter().filter(told).count()
}

/// Two evenings under the sky of Paris, and what goes into the notebook
#[test]
fn the_notebook_fills() {
    on_a_new_account("use_tests::the_notebook_fills", |host| {
        i18n::init(&i18n::SKY);
        gives_all(host);
        gives(host, "date", "echo +0100");
        CLOCK.store(GEMINIDS, Relaxed);

        // The town, then its special evenings
        let mut lea = Person::<App>::opens(None, SIZE);
        lea.clicks("Settings…");
        lea.types("Nowhere at all");
        lea.sees("No town of that name in the list.");
        lea.presses_letter(Modifiers::CTRL, "a");
        lea.types("Paris");
        lea.clicks("Paris, France");
        lea.clicks("Close");
        lea.sees("From Paris, Monday, December 14.");
        drop(lea);

        // Told once, and the notification opens the window on it
        gives(host, "notify-send", "echo show");
        notice();
        notice();
        assert_eq!(told(host), 1);
        let opens = "systemd-run --user --quiet --collect -- /usr/libexec/sterenn-sky --show ";
        let calls = host.calls();
        let shown = calls.iter().find_map(|call| call.strip_prefix(opens));
        let mut lea = Person::<App>::opens(shown.map(str::to_owned), SIZE);
        // (on a disk that refuses it first)
        let kept = sterenn_apps::system::xdg("XDG_DATA_HOME", ".local/share").join("sterenn");
        std::fs::create_dir_all(kept.parent().expect("a folder")).expect("a folder");
        std::fs::write(&kept, "").expect("a file in its place");
        lea.clicks("I saw it");
        lea.sees("“I saw it” did not work");
        std::fs::remove_file(&kept).expect("the file");
        lea.clicks("Try again");
        lea.sees("Seen tonight. It is in your notebook.");
        lea.clicks_in("Saturn", "Show");
        lea.clicks_in("Saturn", "I saw it");
        lea.clicks("Notebook");
        let note = "Note a sight on an evening when it is in the sky.";
        let count = |seen: usize| format!("{seen} of 61 seen from Paris. {note}");
        lea.sees(&count(2));
        lea.clicks_tab(1, 3, 4);
        // (refused again: only what says so closes, not the notebook)
        let new = kept.join("sky/.notebook.json.tmp");
        std::fs::create_dir(&new).expect("a folder in its place");
        for keys in [
            |lea: &mut Person<App>| lea.presses(Named::Escape),
            |lea: &mut Person<App>| lea.presses_with(Modifiers::ALT, Named::ArrowLeft),
        ] {
            lea.clicks("Cassiopeia");
            lea.sees("Not seen yet.");
            lea.clicks("I saw it");
            lea.sees("“I saw it” did not work");
            keys(&mut lea);
            lea.sees(&count(2));
            assert!(!lea.shows("“I saw it” did not work"));
        }
        std::fs::remove_dir(&new).expect("the folder");
        lea.clicks("Cassiopeia");
        lea.clicks("I saw it");
        lea.sees(&count(3));
        // Not Cassiopeia after all, then yes
        lea.clicks("Cassiopeia");
        lea.sees("Seen tonight.");
        lea.clicks("Remove");
        lea.sees(&count(2));
        lea.presses_letter(Modifiers::CTRL, "z");
        lea.sees(&count(3));
        drop(lea);

        // The next evening
        CLOCK.store(GEMINIDS + DAY, Relaxed);
        notice();
        assert_eq!(told(host), 1);
        let mut lea = Person::<App>::opens(None, SIZE);
        lea.sees("From Paris, Tuesday, December 15.");
        lea.clicks("Notebook");
        lea.clicks_tab(1, 3, 4);
        lea.clicks("Cassiopeia");
        lea.sees("Seen on December 14.");
        lea.clicks("Show");
        lea.sees("From Paris, Tuesday, December 15.");
    });
}
