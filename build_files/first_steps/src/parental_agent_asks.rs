// Parental controls, in a session: what a child asks a parent for
// (parental_requests.rs). In a child's session, a site or an application
// that the service refused comes with "Ask a parent", and the parent's
// answer is told. In a parent's session, the children's requests waiting
// are told at login, then as they come, those of the linked computers
// too. Both wait for the service's news (parental_news.rs) between two
// readings. The linked computers' lists are read again every 20 s.

use super::*;
use crate::i18n::tr_n;
use parental_requests::{Answer, Item, Kind, Requests, Time};
use std::time::Duration;
use sterenn_apps::parental_news;

/// A "no" is told once the parent's Undo is gone (its toast lasts a few
/// seconds)
pub(super) const NO_AFTER: u64 = 20;
/// How often a parent's session reads the linked computers' requests
const LINKED_EVERY: Duration = Duration::from_secs(20);

/// The notification of a refusal or an answer: the next one replaces it
static ASKS: Slot = Slot::new((None, None));

/// The longest wait for news (parental_news.rs), in case one was missed
const LONGEST: Duration = Duration::from_secs(300);

/// Waits for news of the requests, at most `longest`. For `poll` when their
/// folder cannot be watched
fn wait_news(watch: &mut Option<parental_news::Watch>, longest: Duration, poll: Duration) {
    if watch.is_none() {
        *watch = parental_news::Watch::new();
    }
    match watch {
        Some(watch) => {
            watch.wait(longest.min(LONGEST));
        }
        None => std::thread::sleep(poll),
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// What a request is for, as people read it: the site, the application's
/// name (an app the list does not have, gone meanwhile or installed for
/// the child alone: the last word of its id), or the time ("30 min more")
pub(super) fn label(item: &Item, apps: &[parental_apps::App]) -> String {
    match item.kind {
        Kind::Site => readable(&item.name),
        Kind::App => apps.iter().find(|app| app.id == item.name).map_or_else(
            || parental_apps::short_name(&item.name),
            |app| app.name.clone(),
        ),
        Kind::Time => match item.as_time() {
            Some(Time::Minutes(minutes, late)) => fill(
                tr(if late {
                    "{} more, past bedtime"
                } else {
                    "{} more"
                }),
                &duration(u64::from(minutes) * 60),
            ),
            _ => tr("a day without a limit").to_owned(),
        },
    }
}

/// The launchers, to name an application: the system's and the child's own
fn apps(lang: &str) -> Vec<parental_apps::App> {
    let mut dirs: Vec<PathBuf> = parental_apps::APP_DIRS.iter().map(PathBuf::from).collect();
    if let Some(home) = host::env("HOME") {
        dirs.insert(
            0,
            Path::new(&home).join(".local/share/flatpak/exports/share/applications"),
        );
    }
    parental_apps::installed_in(&dirs, lang)
}

/// What was refused or answered, and when
type Known = BTreeSet<(Item, u64)>;

/// The refusals and the answers dated later than the session that starts:
/// they were there before it, from a clock that was ahead or while this one
/// is behind (Requests::trim keeps them)
fn there_before(user: &str, started: u64) -> (Known, Known) {
    let later = |known: &(Item, u64)| known.1 > started + 5;
    let refusals = parental_requests::load_blocked(user).into_iter();
    let answers = Requests::load(user).answered.into_iter();
    (
        refusals.map(|b| (b.item, b.unix)).filter(later).collect(),
        answers.map(|a| (a.item, a.unix)).filter(later).collect(),
    )
}

/// In a child's session, as long as it lasts: what was refused since it
/// started, then what a parent answered
pub(super) fn child(user: &str) {
    let mut started = unix_now();
    let lang = i18n::locale();
    let (mut refusals, mut answers) = there_before(user, started);
    let mut watch = parental_news::Watch::new();
    loop {
        let now = unix_now();
        // (the clock was set back since)
        started = started.min(now);
        let blocked = parental_requests::load_blocked(user);
        let new: Vec<&parental_requests::Blocked> = blocked
            .iter()
            .filter(|b| b.unix + 5 >= started && !refusals.contains(&(b.item.clone(), b.unix)))
            .collect();
        // The most recent only (the file has it first)
        if let Some(newest) = new.first() {
            tell_refused(&newest.item, &lang);
        }
        refusals = blocked.iter().map(|b| (b.item.clone(), b.unix)).collect();
        let requests = Requests::load(user);
        for answered in &requests.answered {
            let key = (answered.item.clone(), answered.unix);
            let undoable = answered.answer == Answer::No && now < answered.unix + NO_AFTER;
            if answered.unix + 5 < started || answers.contains(&key) || undoable {
                continue;
            }
            answers.insert(key);
            let by = answered.who.as_ref().map(|who| who.by.as_str());
            tell_answer(&answered.item, answered.answer, by, &lang);
        }
        answers.retain(|(item, unix)| {
            requests
                .answered
                .iter()
                .any(|answered| &answered.item == item && answered.unix == *unix)
        });
        // A "no" still in its Undo time is told once that time is over
        let undo_left = requests
            .answered
            .iter()
            .filter(|answered| answered.answer == Answer::No)
            .filter_map(|answered| (answered.unix + NO_AFTER).checked_sub(now))
            .filter(|left| *left > 0)
            .min();
        wait_news(
            &mut watch,
            undo_left.map_or(LONGEST, |left| Duration::from_secs(left + 1)),
            Duration::from_secs(2),
        );
    }
}

/// "Discord is not allowed", with "Ask a parent"
fn tell_refused(item: &Item, lang: &str) {
    let (title, body) = match item.kind {
        Kind::Site => (
            fill(tr("The site {} is not allowed"), &label(item, &[])),
            tr("This account only opens the sites a parent allowed."),
        ),
        // (more time is asked for in the More time window)
        Kind::App | Kind::Time => (
            fill(tr("{} is not allowed"), &label(item, &apps(lang))),
            tr("A parent must allow it first."),
        ),
    };
    let [kind, name] = item.args();
    show(
        &ASKS,
        Shown {
            title,
            body: body.to_owned(),
            urgent: false,
            stays: true,
        },
        Some(Button {
            label: tr("Ask a parent").to_owned(),
            args: vec!["--ask".to_owned(), kind, name],
            input: item.line(),
        }),
    );
}

/// A parent's answer. `by` names the parent who answered from a linked
/// computer
fn tell_answer(item: &Item, answer: Answer, by: Option<&str>, lang: &str) {
    let what = label(item, &apps(lang));
    let (title, body) = match answer {
        Answer::Today if item.kind == Kind::Time => (
            match by {
                Some(by) => tr("{name} gave you {what}")
                    .replace("{name}", by)
                    .replace("{what}", &what),
                None => fill(tr("A parent gave you {}"), &what),
            },
            tr("For today only.").to_owned(),
        ),
        Answer::Today => (
            fill(tr("You can open {} today"), &what),
            parental_ask::allowed_by(by, true),
        ),
        Answer::Always => (
            fill(tr("You can open {}"), &what),
            parental_ask::allowed_by(by, false),
        ),
        Answer::No => (
            fill(tr("A parent said no to {}"), &what),
            tr("You can ask again tomorrow.").to_owned(),
        ),
    };
    show(
        &ASKS,
        Shown {
            title,
            body,
            urgent: false,
            stays: true,
        },
        None,
    );
}

/// A person's name, as their account has it
fn person(user: &str) -> String {
    let output = host::program("getent")
        .args(["passwd", user])
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    let name = output.split(':').nth(4).unwrap_or_default();
    let name = name.split(',').next().unwrap_or_default().trim();
    if name.is_empty() {
        user.to_owned()
    } else {
        name.to_owned()
    }
}

/// A request waiting, as the parent's notification names it: the child,
/// what for, its id, and the linked computer it was made on
struct Told {
    name: String,
    item: Item,
    id: String,
    computer: Option<String>,
}

/// The requests waiting for an answer here: this computer's children's,
/// and those of the linked computers
fn all_told() -> Vec<Told> {
    let Some(now) = Now::read() else {
        return Vec::new();
    };
    let mut told: Vec<Told> = parental_requests::all_waiting(unix_now(), &now.date)
        .into_iter()
        .map(|(user, asked)| Told {
            name: person(&user),
            item: asked.item,
            id: asked.id,
            computer: None,
        })
        .collect();
    let linked = parental_linked::Linked::read();
    told.extend(linked.waiting(&now).into_iter().map(|waiting| Told {
        name: waiting.child.name.clone(),
        item: waiting.asked.item.clone(),
        id: waiting.asked.id.clone(),
        computer: Some(waiting.computer.to_owned()),
    }));
    told
}

/// Whether some of the requests waiting were not told yet: they are now. By
/// their ids, as the clock can be set back meanwhile
fn some_new(told: &mut BTreeSet<String>, waiting: &[Told]) -> bool {
    let before = told.len();
    told.extend(waiting.iter().map(|one| one.id.clone()));
    told.len() > before
}

/// In a parent's session: the requests waiting at login, then each new one
pub(super) fn parent() {
    let lang = i18n::locale();
    let mut told: BTreeSet<String> = BTreeSet::new();
    let mut watch = parental_news::Watch::new();
    loop {
        let waiting = all_told();
        if some_new(&mut told, &waiting) {
            let (title, body) = match waiting.as_slice() {
                [one] => (
                    tr("{name} asks for {what}")
                        .replace("{name}", &one.name)
                        .replace("{what}", &label(&one.item, &apps(&lang))),
                    match &one.computer {
                        Some(computer) => fill(
                            tr("On “{}”. It waits for your answer in Parental controls."),
                            computer,
                        ),
                        None => tr("It waits for your answer in Parental controls.").to_owned(),
                    },
                ),
                _ => (
                    fill(
                        tr_n(
                            "{} request from your children",
                            "{} requests from your children",
                            waiting.len() as u64,
                        ),
                        &waiting.len().to_string(),
                    ),
                    tr("They wait for your answer in Parental controls.").to_owned(),
                ),
            };
            show(
                &ASKS,
                Shown {
                    title,
                    body,
                    urgent: false,
                    stays: false,
                },
                Some(Button {
                    label: tr("Answer").to_owned(),
                    args: Vec::new(),
                    input: String::new(),
                }),
            );
        }
        // (no folder: the service never ran since the computer started, so
        // no child asked anything yet). Linked: their lists come on their own
        let linked = !sterenn_apps::parental_links::load_peers().is_empty();
        wait_news(
            &mut watch,
            if linked { LINKED_EVERY } else { LONGEST },
            if linked {
                LINKED_EVERY
            } else {
                Duration::from_secs(60)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_is_named_as_people_write_it() {
        let site = Item::new("site", "xn--cole-9oa.fr").unwrap();
        assert_eq!(label(&site, &[]), "école.fr");
    }

    #[test]
    fn tells_the_child_and_names_the_parent() {
        let host = host::Host::new("agent-asks");
        host.program(
            "getent",
            r#"[ "$2" = marie ] && echo "marie:x:1000:1000:Marie Dupont,,,:/home/marie:/bin/bash""#,
        );
        assert_eq!(person("marie"), "Marie Dupont");
        assert_eq!(person("paul"), "paul");
        host.program(
            "sterenn-notify",
            "cat >> \"$ROOT/words\"; echo >> \"$ROOT/words\"; echo 3",
        );
        // (written after the call is noted)
        let words = || std::fs::read_to_string(host.path("/words")).unwrap_or_default();
        let lines = || words().matches('\n').count();
        let told = |count: usize, said: usize| {
            for _ in 0..500 {
                let slot = *ASKS.lock().unwrap();
                let free = slot.0.is_some() && slot.1.is_none();
                if host.calls().len() >= count && lines() >= said && free {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            host.calls()
        };
        let site = Item::new("site", "scratch.mit.edu").unwrap();
        tell_refused(&site, "en");
        let calls = told(3, 3);
        assert!(
            calls[2].ends_with("--action open=Ask a parent"),
            "{calls:?}"
        );
        tell_answer(&site, Answer::Today, None, "en");
        let calls = told(4, 5);
        assert!(calls[3].ends_with("--replace-id 3"), "{calls:?}");
        // Its button opens the window, which reads the site
        host.program("exe", "cat > \"$ROOT/asked\"");
        host.program(
            "sterenn-notify",
            "cat >> \"$ROOT/words\"; echo 3; echo open",
        );
        tell_refused(&site, "en");
        host::wait_for("the window", || {
            std::fs::read_to_string(host.path("/asked")).is_ok_and(|name| name == site.line())
        });
        let calls = host.calls();
        assert!(calls.contains(&"exe --ask site -".to_owned()), "{calls:?}");
        // The site is on no command line
        assert!(!calls.iter().any(|call| call.contains("scratch")));
        for _ in 0..500 {
            if lines() >= 7 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            words(),
            "The site scratch.mit.edu is not allowed\n\
             This account only opens the sites a parent allowed.\n\
             <a>Ask a parent</a>\n\
             You can open scratch.mit.edu today\n\
             A parent allowed it until midnight.\n\
             The site scratch.mit.edu is not allowed\n\
             This account only opens the sites a parent allowed.\n\
             <a>Ask a parent</a>"
        );
    }

    /// At login, what is dated later (the clock was ahead, or this one is
    /// behind) was told before: it is not told again
    #[test]
    fn what_was_there_before_the_session_is_not_told() {
        let host = host::Host::new("agent-asks-before");
        let started = 1_798_304_400;
        let site = |name: &str| Item::new("site", name).unwrap();
        assert_eq!(there_before("lea", started), Default::default());
        let mut blocked = Vec::new();
        parental_requests::note_blocked(&mut blocked, site("a.org"), started - 60);
        parental_requests::note_blocked(&mut blocked, site("b.org"), started + 3600);
        let mut requests = Requests::default();
        let ahead = started + 30 * 86_400;
        requests.answer(site("c.org"), Answer::No, false, started - 60, "2026-12-26");
        requests.answer(site("d.org"), Answer::Today, false, ahead, "2027-01-25");
        let folder = "/var/lib/sterenn/parental-controls";
        let blocked = parental_requests::blocked_json(&blocked);
        host.write(&format!("{folder}/lea.blocked"), &blocked);
        host.write(&format!("{folder}/lea.requests"), &requests.to_json());
        let (refusals, answers) = there_before("lea", started);
        assert_eq!(refusals, [(site("b.org"), started + 3600)].into());
        assert_eq!(answers, [(site("d.org"), ahead)].into());
    }

    /// Each request is told once, one made after the clock was set back too
    #[test]
    fn each_request_is_told_once() {
        let asked = |id: &str| Told {
            name: "Tom".to_owned(),
            item: Item::new("site", "a.org").unwrap(),
            id: id.to_owned(),
            computer: None,
        };
        let mut told = BTreeSet::new();
        assert!(!some_new(&mut told, &[]));
        assert!(some_new(&mut told, &[asked("a")]));
        assert!(!some_new(&mut told, &[asked("a")]));
        assert!(some_new(&mut told, &[asked("a"), asked("b")]));
        // One answered, then another
        assert!(!some_new(&mut told, &[asked("b")]));
        assert!(some_new(&mut told, &[asked("b"), asked("c")]));
        assert!(!some_new(&mut told, &[asked("c")]));
    }

    #[test]
    fn an_application_is_named_as_its_launcher_says() {
        let apps = [parental_apps::App {
            id: "com.discordapp.Discord".to_owned(),
            name: "Discord".to_owned(),
            comment: String::new(),
            icon: String::new(),
            flatpak: None,
            program: None,
            categories: Vec::new(),
        }];
        let item = |kind, name| Item::new(kind, name).expect("an item");
        assert_eq!(
            label(&item("app", "com.discordapp.Discord"), &apps),
            "Discord"
        );
        // Not in the list: the last word of its id
        assert_eq!(label(&item("app", "org.example.Gone"), &apps), "Gone");
        assert_eq!(
            label(&item("site", "scratch.mit.edu"), &apps),
            "scratch.mit.edu"
        );
    }
}
