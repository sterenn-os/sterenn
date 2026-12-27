// The applet of a child's panel through a day: Tom opens it from time to
// time, a parent changes his rules meanwhile.

use super::*;
use crate::use_check::{self, Person, gives, on_a_new_account};
use sterenn_apps::host::Host;

/// The applet's popup, as a window. It reads the time again more often than
/// in a panel
struct Open(Panel);

impl cosmic::Application for Open {
    type Executor = cosmic::executor::Default;
    type Flags = String;
    type Message = PanelMessage;
    const APP_ID: &'static str = PANEL_ID;

    fn core(&self) -> &Core {
        &self.0.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.0.core
    }

    fn init(core: Core, user: String) -> (Self, Task<PanelMessage>) {
        let (panel, task) = Panel::init(core, user);
        (Open(panel), task)
    }

    fn subscription(&self) -> Subscription<PanelMessage> {
        cosmic::iced::time::every(std::time::Duration::from_millis(200)).map(|_| PanelMessage::Tick)
    }

    fn update(&mut self, message: PanelMessage) -> Task<PanelMessage> {
        self.0.update(message)
    }

    fn view(&self) -> Element<'_, PanelMessage> {
        self.0.view_window(window::Id::RESERVED)
    }
}

/// Saturday 26 December 2026
const TODAY: &str = "2026-12-26";
const MIDNIGHT: i64 = 1_798_239_600;
const STATE: &str = "/var/lib/sterenn/parental-controls";

/// The clock of the computer, and the minutes Tom used it today
fn it_is(host: &Host, hour: i64, minute: i64, used: u64) {
    let now = MIDNIGHT + (hour * 60 + minute) * 60;
    gives(
        host,
        "date",
        &format!("echo {TODAY} {hour} {minute} 6 {now}"),
    );
    let day = serde_json::json!({
        "today": {"date": TODAY, "weekday": 6, "seconds": used * 60, "hours": [], "apps": {}},
        "history": [],
    });
    host.write(&format!("{STATE}/tom.json"), &day.to_string());
}

fn rules(host: &Host, change: impl FnOnce(&mut Rules)) {
    let mut rules = Rules {
        limit_enabled: true,
        limits: [120; 7],
        bedtime_enabled: true,
        ..Rules::default()
    };
    change(&mut rules);
    host.write(
        &format!("{}/tom.json", parental_rules::CONFIG_DIR),
        &rules.to_json(),
    );
}

/// What the popup says, from top to bottom
fn says(tom: &mut Person<Open>, words: &[&str]) {
    tom.until(|tom| tom.texts() == words);
}

#[test]
fn a_child_looks_at_the_time_left() {
    let test = "parental_panel::use_tests::a_child_looks_at_the_time_left";
    on_a_new_account(test, |host| {
        use_check::gives_all(host);
        let (ask, day) = ("Ask for more time", "out of 2 h today");
        let night = "No computer from 21:30";
        rules(host, |_| {});
        it_is(host, 16, 0, 30);
        let mut tom = Person::<Open>::opens("tom".to_owned(), (420.0, 500.0));
        let closes = "Your session closes at 17:30";
        says(&mut tom, &["1 h 30 min left", day, closes, night, ask]);
        // The last minutes, then none
        it_is(host, 17, 22, 112);
        says(&mut tom, &["8 min left", day, closes, night, ask]);
        it_is(host, 17, 30, 120);
        says(&mut tom, &["Your time is up", day, night, ask]);
        // His request opens its own window: the popup is still right
        tom.clicks(ask);
        // A parent gives half an hour, then the whole day
        let gives_time = |minutes: u32| {
            let at = MIDNIGHT + (17 * 60 + 30) * 60;
            host.write(&format!("{STATE}/tom.extra"), &format!("{at} {minutes}\n"));
        };
        gives_time(30);
        let (more, closes) = ("out of 2 h 30 min today", "Your session closes at 18:00");
        says(&mut tom, &["30 min left", more, closes, night, ask]);
        gives_time(0);
        let lifted = "A parent removed today’s limit.";
        says(&mut tom, &["No time limit today", lifted]);
        std::fs::remove_file(host.path(&format!("{STATE}/tom.extra"))).expect("the time given");

        // Over the limit with only a warning, or with the apps for school
        rules(host, |rules| rules.warn_only = true);
        it_is(host, 18, 0, 150);
        let open = "Your session stays open";
        says(&mut tom, &["Time over by 30 min", day, open, night, ask]);
        it_is(host, 16, 0, 30);
        let ends = "Your screen time ends at 17:30";
        says(&mut tom, &["1 h 30 min left", day, ends, night, ask]);
        rules(host, |rules| rules.school_enabled = true);
        let school = "At 17:30, only the apps for school stay open";
        says(&mut tom, &["1 h 30 min left", day, school, night, ask]);
        it_is(host, 18, 0, 120);
        let school = "Only the apps for school stay open";
        let closes = "Your session closes at 21:30";
        says(&mut tom, &["Your time is up", day, school, closes, ask]);

        // Bedtime alone, then no rule on the time any more
        rules(host, |rules| rules.limit_enabled = false);
        says(&mut tom, &["3 h 30 min left", closes, ask]);
        rules(host, |rules| {
            rules.limit_enabled = false;
            rules.bedtime_enabled = false;
        });
        says(&mut tom, &[]);
    });
}
