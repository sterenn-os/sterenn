// The agent of an account with rules (parental_agent.rs): told once, in a
// notification, that an administrator set rules on the account and what
// they see. Nobody's time is kept without their knowing, even with every
// rule off. A new child learns it in the first steps tour instead.

use super::parental_agent::{Shown, Slot, show};
use sterenn_apps::i18n::tr;
use sterenn_apps::system;

/// Where the account notes that it was told, taken away with its rules
const TOLD: &str = "sterenn/parental-told";
static NOTICE: Slot = Slot::new((None, None));

/// At each round of the agent. `asked`: the notification was asked for in
/// this session (once: without a notification service, the next session
/// asks again).
pub(super) fn follow(rules: bool, asked: &mut bool) {
    follow_in(&NOTICE, rules, asked);
}

fn follow_in(slot: &'static Slot, rules: bool, asked: &mut bool) {
    let told = system::xdg("XDG_STATE_HOME", ".local/state").join(TOLD);
    if !rules {
        *asked = false;
        let _ = std::fs::remove_file(told);
        return;
    }
    if told.exists() {
        return;
    }
    let seen = slot.lock().unwrap_or_else(|e| e.into_inner()).0.is_some();
    if (*asked && seen) || (!*asked && system::tour_opens()) {
        let _ = told.parent().map(std::fs::create_dir_all);
        if let Err(error) = std::fs::write(&told, "") {
            eprintln!("Could not note that the account was told of its rules: {error}");
        }
        *asked = true;
    } else if !*asked {
        *asked = true;
        let shown = Shown {
            title: tr("Parental controls are on for this account").to_owned(),
            body: tr(
                "An administrator of this computer sees its screen time and the apps it uses.",
            )
            .to_owned(),
            urgent: false,
            stays: true,
        };
        show(slot, shown, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_apps::host::Host;

    #[test]
    fn told_once_while_it_has_rules() {
        static SLOT: Slot = Slot::new((None, None));
        let host = Host::new("parental-told");
        host.program("notify-send", "echo 7");
        let notices = || host.calls().len();
        let mut asked = false;
        follow_in(&SLOT, false, &mut asked);
        assert_eq!(notices(), 0);
        follow_in(&SLOT, true, &mut asked);
        while SLOT.lock().unwrap().0.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // Seen: noted, and nothing more, in the next session either
        for mut asked in [true, false, false] {
            follow_in(&SLOT, true, &mut asked);
            assert!(
                system::xdg("XDG_STATE_HOME", ".local/state")
                    .join(TOLD)
                    .exists()
            );
        }
        assert_eq!(notices(), 1);
        assert!(host.calls()[0].contains("--urgency normal"));
        // Rules removed, then set again: told again
        follow_in(&SLOT, false, &mut asked);
        follow_in(&SLOT, true, &mut asked);
        while notices() < 2 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// A new child: the tour opens, with a page on the rules
    #[test]
    fn the_tour_tells_a_new_child() {
        static SLOT: Slot = Slot::new((None, None));
        let host = Host::new("parental-told-tour");
        let pending = system::config_dir().join("sterenn/first-steps-pending");
        std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
        std::fs::write(&pending, "").unwrap();
        let mut asked = false;
        follow_in(&SLOT, true, &mut asked);
        std::fs::remove_file(&pending).unwrap();
        follow_in(&SLOT, true, &mut asked);
        follow_in(&SLOT, true, &mut false);
        assert!(host.calls().is_empty());
    }
}
