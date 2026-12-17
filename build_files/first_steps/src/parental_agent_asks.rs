// Parental controls, in a session: what a child asks a parent for
// (parental_requests.rs). In a child's session, a site or an application
// that the service refused comes with "Ask a parent", and the parent's
// answer is told. In a parent's session, the children's requests waiting
// are told at login, then as they come. Both wait for the service's news
// (parental_news.rs) between two readings.

use super::*;
use crate::i18n::tr_n;
use parental_requests::{Answer, Item, Kind, Requests};
use std::time::Duration;
use sterenn_apps::parental_news;

/// A "no" is told once the parent's Undo is gone (its toast lasts a few
/// seconds)
const NO_AFTER: u64 = 20;

/// The notification of a refusal or an answer: the next one replaces it
static ASKS: Slot = Slot::new((None, None));

/// The longest wait for news (parental_news.rs), in case one was missed
const LONGEST: Duration = Duration::from_secs(300);

/// Waits for news of the requests, at most `longest`; for `poll` when their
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

/// What a request is for, as people read it: the site, or the
/// application's name (an app the list does not have, gone meanwhile or
/// installed for the child alone: the last word of its id)
pub(super) fn label(item: &Item, apps: &[parental_apps::App]) -> String {
    match item.kind {
        Kind::Site => item.name.clone(),
        Kind::App => apps.iter().find(|app| app.id == item.name).map_or_else(
            || parental_apps::short_name(&item.name),
            |app| app.name.clone(),
        ),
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

/// In a child's session, as long as it lasts: what was refused since it
/// started, then what a parent answered
pub(super) fn child(user: &str) {
    let started = unix_now();
    let lang = i18n::locale();
    let mut refusals: BTreeSet<(Item, u64)> = BTreeSet::new();
    let mut answers: BTreeSet<(Item, u64)> = BTreeSet::new();
    let mut watch = parental_news::Watch::new();
    loop {
        let now = unix_now();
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
            tell_answer(&answered.item, answered.answer, &lang);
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
            fill(tr("The site {} is not allowed"), &item.name),
            tr("This account only opens the sites a parent allowed."),
        ),
        Kind::App => (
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
        }),
    );
}

fn tell_answer(item: &Item, answer: Answer, lang: &str) {
    let what = label(item, &apps(lang));
    let (title, body) = match answer {
        Answer::Today => (
            fill(tr("You can open {} today"), &what),
            tr("A parent allowed it until midnight."),
        ),
        Answer::Always => (
            fill(tr("You can open {}"), &what),
            tr("A parent allowed it."),
        ),
        Answer::No => (
            fill(tr("A parent said no to {}"), &what),
            tr("You can ask again tomorrow."),
        ),
    };
    show(
        &ASKS,
        Shown {
            title,
            body: body.to_owned(),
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

/// In a parent's session: the requests waiting at login, then each new one
pub(super) fn parent() {
    let lang = i18n::locale();
    let mut told = 0;
    let mut watch = parental_news::Watch::new();
    loop {
        let waiting = parental_requests::all_waiting(unix_now());
        let newest = waiting
            .iter()
            .map(|(_, asked)| asked.unix)
            .max()
            .unwrap_or(0);
        if newest > told {
            told = newest;
            let title = match waiting.as_slice() {
                [(user, asked)] => tr("{name} asks for {what}")
                    .replace("{name}", &person(user))
                    .replace("{what}", &label(&asked.item, &apps(&lang))),
                _ => fill(
                    tr_n(
                        "{} request from your children",
                        "{} requests from your children",
                        waiting.len() as u64,
                    ),
                    &waiting.len().to_string(),
                ),
            };
            show(
                &ASKS,
                Shown {
                    title,
                    body: tr("They wait for your answer in Parental controls.").to_owned(),
                    urgent: false,
                    stays: false,
                },
                Some(Button {
                    label: tr("Answer").to_owned(),
                    args: Vec::new(),
                }),
            );
        }
        // (no folder: the service never ran since the computer started, so
        // no child asked anything yet)
        wait_news(&mut watch, LONGEST, Duration::from_secs(60));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_the_child_and_names_the_parent() {
        let host = host::Host::new("agent-asks");
        host.program(
            "getent",
            r#"[ "$2" = marie ] && echo "marie:x:1000:1000:Marie Dupont,,,:/home/marie:/bin/bash""#,
        );
        assert_eq!(person("marie"), "Marie Dupont");
        assert_eq!(person("paul"), "paul");
        host.program("notify-send", "echo 3");
        let told = |count: usize| {
            for _ in 0..500 {
                let slot = *ASKS.lock().unwrap();
                if host.calls().len() >= count && slot.0.is_some() && slot.1.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            host.calls()
        };
        let site = Item::new("site", "scratch.mit.edu").unwrap();
        tell_refused(&site, "en");
        let calls = told(3);
        assert!(
            calls[2].ends_with(
                "--action open=Ask a parent The site scratch.mit.edu is not allowed \
                 This account only opens the sites a parent allowed."
            ),
            "{calls:?}"
        );
        tell_answer(&site, Answer::Today, "en");
        let calls = told(4);
        assert!(
            calls[3].ends_with(
                "--replace-id 3 You can open scratch.mit.edu today \
                 A parent allowed it until midnight."
            ),
            "{calls:?}"
        );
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
