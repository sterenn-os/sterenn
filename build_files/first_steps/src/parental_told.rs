// The agent of an account with rules (parental_agent.rs): told once, in a
// notification, that an administrator set rules on the account and what
// they see. Nobody's time is kept without their knowing, even with every
// rule off. For a new child it comes once the first steps tour is closed,
// which shows the rules and not what the parents see.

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
    if *asked && seen {
        let _ = told.parent().map(std::fs::create_dir_all);
        if let Err(error) = std::fs::write(&told, "") {
            eprintln!("Could not note that the account was told of its rules: {error}");
        }
    } else if !*asked && !system::tour_opens() {
        *asked = true;
        let shown = Shown {
            title: tr("Parental controls are on for this account").to_owned(),
            body: tr("A parent sees your screen time and the apps you use.").to_owned(),
            urgent: false,
            stays: true,
        };
        show(slot, shown, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sterenn_apps::host::{Host, wait_for};

    #[test]
    fn told_once_while_it_has_rules() {
        static SLOT: Slot = Slot::new((None, None));
        let host = Host::new("parental-told");
        host.program("sterenn-notify", "echo 7");
        let notices = || host.calls().len();
        let mut asked = false;
        follow_in(&SLOT, false, &mut asked);
        assert_eq!(notices(), 0);
        follow_in(&SLOT, true, &mut asked);
        wait_for("the first notice", || SLOT.lock().unwrap().0.is_some());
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
        wait_for("the second notice", || notices() == 2);
    }

    /// A new child: once the tour is closed
    #[test]
    fn a_new_child_is_told_after_the_tour() {
        static SLOT: Slot = Slot::new((None, None));
        let host = Host::new("parental-told-tour");
        host.program("sterenn-notify", "echo 7");
        let pending = system::config_dir().join("sterenn/first-steps-pending");
        std::fs::create_dir_all(pending.parent().unwrap()).unwrap();
        std::fs::write(&pending, "").unwrap();
        let mut asked = false;
        for _ in 0..2 {
            follow_in(&SLOT, true, &mut asked);
        }
        assert!(host.calls().is_empty() && !asked);
        std::fs::remove_file(&pending).unwrap();
        follow_in(&SLOT, true, &mut asked);
        wait_for("the notice", || host.calls().len() == 1);
    }
}
