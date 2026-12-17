// The words of the list: where a line stands, why it failed, sizes and
// times left, days and hours as the session language writes them, a
// video's length and quality.

use crate::App;
use crate::downloads_client::{self as client, Line, When};
use crate::downloads_menu::reaches;
use sterenn_apps::downloads_browser_list as browser_list;
use sterenn_apps::downloads_list::{self as list, Item, Problem, State, step};
use sterenn_apps::downloads_torrent_list::step as torrent_step;
use sterenn_apps::i18n::{fill, language, tr, tr_n};
use sterenn_apps::units;

pub const TEXTS: &[&str] = &[
    "{}%",
    "about {} min left",
    "about {} h left",
    "{} of {}",
    "Today at {}",
    "Yesterday at {}",
    "Waiting for its turn.",
    "Waiting for its turn: two large files download at a time.",
    "Waiting for the connection. It resumes by itself.",
    "Paused",
    // {} is a browser ("Via Firefox"): it downloads the file itself
    "Via {}",
    "Open {} to resume it.",
    "This link has expired. Paste a new link from its site: it resumes from here.",
    "Not enough room on this computer: {} missing.",
    "The site no longer has this file.",
    "The site asks you to sign in: download it from your browser.",
    "This link opens a web page, not a file.",
    "The connection to this site could not be checked: nothing was downloaded.",
    "The site kept failing. Try again later.",
    "The file could not be written in your Downloads folder.",
    "This is not a web link.",
    "The download stopped. Try again.",
    "Looking at the page…",
    "Finishing: picture and sound are put together…",
    "The site asks to slow down. It resumes by itself in {} min.",
    "This site changed its pages. The video tool is updated, then it starts again.",
    "This video is no longer on its site.",
    "The site asks you to sign in: this video can only be watched in your browser.",
    "This video is protected: it can only be watched on its site.",
    "This is a live broadcast: it can be saved once it has ended.",
    "The site does not show this video in your country.",
    "This video is for adults: it is not saved on this account.",
    "Saving videos from web pages is turned off for your account. A parent can turn it on in Parental controls.",
    "This site changed its pages and the video tool cannot read it yet. Try again in a few days.",
    "No video found on this page.",
    "No source for 24 hours. Try again later.",
    "This torrent cannot be read.",
    "Torrents are turned off for your account. A parent can turn them on in Parental controls.",
    // What a torrent's line is doing
    "Looking for the list of files…",
    "Looking for sources…",
    "No source for now. It resumes by itself.",
    "Checking what is already here…",
    "Finishing: the files are checked…",
    // How many computers send it pieces now
    "{} source",
    "{} sources",
    // When the video tool was last found up to date (after "Version of
    // 12/14/2026 · ")
    "checked today at {}",
    "checked yesterday at {}",
    "checked on {}",
    // A video's length
    "{} s",
    "{} min",
    "{} h",
    "{} h {} min",
    // The qualities a video is saved in
    "Best available",
    "Best available ({})",
    "Full HD (1080p)",
    "HD (720p)",
    "Light (480p)",
    "Sound only",
];

/// "45%", rounded down: never 100% before the end
pub(crate) fn percent(share: f64) -> String {
    let percent = (share.clamp(0.0, 1.0) * 100.0).floor() as u32;
    fill(tr("{}%"), &percent.to_string())
}

/// "about 3 min left", "about 2 h left"
pub(crate) fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60).max(1);
    if minutes < 60 {
        fill(tr("about {} min left"), &minutes.to_string())
    } else {
        fill(tr("about {} h left"), &minutes.div_ceil(60).to_string())
    }
}

/// "2.0 GB of 4.7 GB"
pub(crate) fn of(got: u64, size: u64) -> String {
    tr("{} of {}")
        .replacen("{}", &units::size(got), 1)
        .replacen("{}", &units::size(size), 1)
}

/// What a video line is doing that a file's does not: the tool looks at
/// the page, puts picture and sound together, waits for the site
fn video_stands(item: &Item) -> Option<String> {
    item.video.as_ref()?;
    let words = match (item.state, item.step.as_str()) {
        (State::Running, step::LOOK) => tr("Looking at the page…").to_owned(),
        (State::Running, step::FINISH) => {
            tr("Finishing: picture and sound are put together…").to_owned()
        }
        (State::Running, step::UPDATE) => {
            tr("This site changed its pages. The video tool is updated, then it starts again.")
                .to_owned()
        }
        (State::Offline, step::SLOW) => {
            let minutes = item.wait.map_or(1, |seconds| seconds.div_ceil(60)).max(1);
            fill(
                tr("The site asks to slow down. It resumes by itself in {} min."),
                &minutes.to_string(),
            )
        }
        _ => return None,
    };
    Some(words)
}

/// What a torrent's line is doing that a file's does not: its list of
/// files, its sources, the check of what is already here
fn torrent_stands(item: &Item) -> Option<String> {
    item.torrent.as_ref()?;
    if item.state != State::Running {
        return None;
    }
    let words = match item.step.as_str() {
        torrent_step::LIST => tr("Looking for the list of files…"),
        torrent_step::SOURCES => tr("Looking for sources…"),
        torrent_step::NOSOURCE => tr("No source for now. It resumes by itself."),
        torrent_step::CHECK => tr("Checking what is already here…"),
        torrent_step::FINISH => tr("Finishing: the files are checked…"),
        _ => return None,
    };
    Some(words.to_owned())
}

/// "23 sources"
pub(crate) fn sources(count: u32) -> String {
    fill(
        tr_n("{} source", "{} sources", u64::from(count)),
        &count.to_string(),
    )
}

/// Where a line under way stands, in words, and whether it needs the person
pub(crate) fn stands(app: &App, line: &Line) -> (String, bool) {
    let item = &line.item;
    let figures = |end: &str| {
        let mut parts = Vec::new();
        if item.mirror {
            parts.push(fill(
                tr("Via {}"),
                browser_list::browser_name(&item.browser),
            ));
        }
        match item.size {
            // Nothing arrived yet: the size alone says more than "0%"
            Some(size) if size > 0 && item.got > 0 => {
                parts.push(percent(item.got as f64 / size as f64));
                parts.push(of(item.got, size));
            }
            _ if item.got > 0 => parts.push(units::size(item.got)),
            Some(size) => parts.push(units::size(size)),
            None => {}
        }
        if !end.is_empty() {
            parts.push(end.to_owned());
        }
        parts.join(" · ")
    };
    if let Some(words) = video_stands(item).or_else(|| torrent_stands(item)) {
        return (words, false);
    }
    match item.state {
        State::Running => {
            let mut left = item.left.map(time_left).unwrap_or_default();
            if let Some(torrent) = item.torrent.as_ref().filter(|torrent| torrent.sources > 0) {
                left = [left, sources(torrent.sources)]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · ");
            }
            let starting = item.got == 0 && item.speed == 0;
            (
                figures(if starting { tr("Starting…") } else { &left }),
                false,
            )
        }
        State::Waiting => {
            let large_running = app
                .lines()
                .iter()
                .filter(|other| other.item.state == State::Running && other.item.is_large())
                .count();
            let words = if item.is_large() && large_running >= 2 {
                tr("Waiting for its turn: two large files download at a time.")
            } else {
                tr("Waiting for its turn.")
            };
            (figures(words), false)
        }
        State::Offline => (
            figures(tr("Waiting for the connection. It resumes by itself.")),
            false,
        ),
        State::Paused if item.mirror && !reaches(app, item) => (
            figures(&fill(
                tr("Open {} to resume it."),
                browser_list::browser_name(&item.browser),
            )),
            false,
        ),
        State::Paused => (figures(tr("Paused")), false),
        State::Expired => (
            tr("This link has expired. Paste a new link from its site: it resumes from here.")
                .to_owned(),
            true,
        ),
        State::Full => {
            let left = item.size.unwrap_or(0).saturating_sub(item.got);
            let missing = app.snapshot.as_ref().map_or(left, |snapshot| {
                (left + 200_000_000).saturating_sub(snapshot.free)
            });
            (
                fill(
                    tr("Not enough room on this computer: {} missing."),
                    &units::size(missing.max(1)),
                ),
                true,
            )
        }
        State::Failed if item.torrent.is_some() => {
            (torrent_problem_words(item.problem).to_owned(), true)
        }
        State::Failed => (
            problem_words(item.problem, item.video.is_some()).to_owned(),
            true,
        ),
        State::Done => (String::new(), false),
    }
}

/// Why a line failed, or why a link was left aside, in words; a video's
/// in its own words
pub fn problem_words(problem: Problem, video: bool) -> &'static str {
    match problem {
        Problem::Missing if video => tr("This video is no longer on its site."),
        Problem::Denied | Problem::SignIn if video => {
            tr("The site asks you to sign in: this video can only be watched in your browser.")
        }
        Problem::Missing => tr("The site no longer has this file."),
        Problem::Denied | Problem::SignIn => {
            tr("The site asks you to sign in: download it from your browser.")
        }
        Problem::Page => tr("This link opens a web page, not a file."),
        Problem::Insecure => {
            tr("The connection to this site could not be checked: nothing was downloaded.")
        }
        Problem::Server => tr("The site kept failing. Try again later."),
        Problem::Disk => tr("The file could not be written in your Downloads folder."),
        Problem::Link => tr("This is not a web link."),
        Problem::Protected => tr("This video is protected: it can only be watched on its site."),
        Problem::Live => tr("This is a live broadcast: it can be saved once it has ended."),
        Problem::Country => tr("The site does not show this video in your country."),
        Problem::Adult => tr("This video is for adults: it is not saved on this account."),
        Problem::Off => tr(
            "Saving videos from web pages is turned off for your account. A parent can turn it on in Parental controls.",
        ),
        Problem::Unreadable => tr(
            "This site changed its pages and the video tool cannot read it yet. Try again in a few days.",
        ),
        Problem::NoVideo => tr("No video found on this page."),
        Problem::NoSource => tr("No source for 24 hours. Try again later."),
        Problem::Torrent => tr("This torrent cannot be read."),
        Problem::None | Problem::Other => tr("The download stopped. Try again."),
    }
}

/// Why a torrent failed, or was left aside: a file's words, a parent's
/// rule in its own
pub fn torrent_problem_words(problem: Problem) -> &'static str {
    match problem {
        Problem::Off => tr(
            "Torrents are turned off for your account. A parent can turn them on in Parental controls.",
        ),
        _ => problem_words(problem, false),
    }
}

/// When a file arrived: "14:32" under the Today and Yesterday headings,
/// "Today at 14:32" without them (albums, search), else the date
/// ("12/4/2026", "04/12/2026")
pub(crate) fn moment(app: &App, ended: u64, headed: bool) -> String {
    let local = ended as i64 + app.offset;
    let day = local.div_euclid(86_400);
    let minutes = local.rem_euclid(86_400) / 60;
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let headed = headed && app.query.trim().is_empty();
    match client::when(ended, list::now(), app.offset) {
        When::Today | When::Yesterday if headed => time,
        When::Today => fill(tr("Today at {}"), &time),
        When::Yesterday => fill(tr("Yesterday at {}"), &time),
        _ => date(day),
    }
}

/// When a file arrived, with its time even long ago: "Today at 14:32",
/// "12/4/2026 14:32"
pub(crate) fn arrived(app: &App, ended: u64) -> String {
    let local = ended as i64 + app.offset;
    let minutes = local.rem_euclid(86_400) / 60;
    match client::when(ended, list::now(), app.offset) {
        When::Today | When::Yesterday => moment(app, ended, false),
        _ => format!(
            "{} {:02}:{:02}",
            date(local.div_euclid(86_400)),
            minutes / 60,
            minutes % 60
        ),
    }
}

/// A day (days since 1970) as the session language writes dates
pub fn date(day: i64) -> String {
    // (Howard Hinnant's civil_from_days)
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let of_era = z - era * 146_097;
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * of_year + 2) / 153;
    let d = of_year - (153 * shifted + 2) / 5 + 1;
    let m = if shifted < 10 {
        shifted + 3
    } else {
        shifted - 9
    };
    let y = year_of_era + era * 400 + i64::from(m <= 2);
    match language() {
        None => format!("{m}/{d}/{y}"),
        Some("de" | "pl") => format!("{d}.{m}.{y}"),
        Some("nl") => format!("{d}-{m}-{y}"),
        Some("fr" | "es" | "it" | "pt_BR") => format!("{d:02}/{m:02}/{y}"),
        // (a new language: tests/check-languages.py asks for its own line)
        Some(_) => format!("{d:02}/{m:02}/{y}"),
    }
}

/// When the video tool was last found up to date: "checked today at
/// 14:02", "checked on 12/4/2026"
pub(crate) fn checked(app: &App, at: u64) -> String {
    let local = at as i64 + app.offset;
    let minutes = local.rem_euclid(86_400) / 60;
    let time = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    match client::when(at, list::now(), app.offset) {
        When::Today => fill(tr("checked today at {}"), &time),
        When::Yesterday => fill(tr("checked yesterday at {}"), &time),
        _ => fill(tr("checked on {}"), &date(local.div_euclid(86_400))),
    }
}

/// A video's length: "45 s", "52 min", "1 h 05 min" ("14 h 20 min" for a
/// whole list)
pub fn length(seconds: u64) -> String {
    if seconds < 60 {
        return fill(tr("{} s"), &seconds.max(1).to_string());
    }
    let minutes = (seconds + 30) / 60;
    if minutes < 60 {
        return fill(tr("{} min"), &minutes.to_string());
    }
    match minutes % 60 {
        0 => fill(tr("{} h"), &(minutes / 60).to_string()),
        left => tr("{} h {} min")
            .replacen("{}", &(minutes / 60).to_string(), 1)
            .replacen("{}", &format!("{left:02}"), 1),
    }
}

/// The name of a quality (list::QUALITIES), as the details say it
pub fn quality_name(quality: &str) -> &'static str {
    match quality {
        "best" => tr("Best available"),
        "720" => tr("HD (720p)"),
        "480" => tr("Light (480p)"),
        "sound" => tr("Sound only"),
        _ => tr("Full HD (1080p)"),
    }
}

/// "Best available (4K)": the height beyond Full HD a video comes in
pub fn best_name(top: u64) -> String {
    let height = match top {
        2160.. => "4K".to_owned(),
        _ => format!("{top}p"),
    };
    fill(tr("Best available ({})"), &height)
}

/// The day of a version of the video tool ("2026.12.14.235905"), as days
/// since 1970
/// The day of a version of the video tool as people say it ("December 14")
pub fn version_spoken(version: &str) -> Option<String> {
    version_day(version)?;
    let mut parts = version.split('.').skip(1).map(|part| part.parse().ok());
    sterenn_apps::days::day(parts.next()??, parts.next()??)
}

pub fn version_day(version: &str) -> Option<i64> {
    let mut parts = version.split('.').map(|part| part.parse::<i64>().ok());
    let (y, m, d) = (parts.next()??, parts.next()??, parts.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    // (Howard Hinnant's days_from_civil)
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let of_era_days = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(era * 146_097 + of_era_days - 719_468)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(version_day("2026.12.14.235905"), Some(20_801));
        assert_eq!(version_day("1970.01.01"), Some(0));
        assert_eq!(version_day("2024.02.29"), Some(19_782));
        assert_eq!(version_day("nightly"), None);
        assert_eq!(version_day("2026.13.01"), None);
        if language().is_none() {
            assert_eq!(
                version_spoken("2026.12.14.235905").as_deref(),
                Some("December 14")
            );
        }
    }

    #[test]
    fn dates() {
        if language().is_none() {
            // 2026-12-14
            assert_eq!(date(20_801), "12/14/2026");
            assert_eq!(date(0), "1/1/1970");
            assert_eq!(time_left(61), "about 2 min left");
            assert_eq!(percent(0.999), "99%");
            assert_eq!(length(3_150), "53 min");
            assert_eq!(length(3_900), "1 h 05 min");
            assert_eq!(length(7_200), "2 h");
            assert_eq!(best_name(2160), "Best available (4K)");
        }
    }
}
