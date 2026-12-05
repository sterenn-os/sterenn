// Progress of a system download, for the progress bar of the Updates page.
//
// sterenn-bootc (the bootc that uupd and sterenn-updates-helper run)
// copies bootc's progress, JSON lines written to its --progress-fd, to
// PROGRESS. Each line is an event: "ProgressBytes" while the image is
// downloaded (task "pulling": bytes and bytesTotal of what is left to
// download), then "ProgressSteps" while it is imported and staged (and when
// a pull is tried again, which is no step forward). Only the last complete
// line matters. The file is removed when bootc ends.

use crate::i18n::tr;
use crate::units::size;
use cosmic::iced::futures::{SinkExt, Stream};
use std::io::{Read, Seek, SeekFrom};
use std::time::{Duration, SystemTime};

pub const PROGRESS: &str = "/run/sterenn/update-progress.jsonl";
/// bootc writes an event at least every few seconds while it downloads;
/// an older file was left by a download that was stopped
const FRESH: Duration = Duration::from_secs(60);

pub const TEXTS: &[&str] = &[
    "Downloading the new version: {done} of {total} ({percent}%)",
    "Preparing the new version…",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Progress {
    /// Bytes downloaded and to download
    Download { done: u64, total: u64 },
    /// Import and staging of the downloaded image, for the next restart:
    /// steps done and total
    Prepare { done: u64, total: u64 },
}

impl Progress {
    /// Share done, from 0 to 1 (None when unknown)
    pub fn fraction(&self) -> Option<f32> {
        let (Self::Download { done, total } | Self::Prepare { done, total }) = *self;
        (total > 0).then(|| (done.min(total) as f64 / total as f64) as f32)
    }

    /// What the bar shows under it, in the session language
    pub fn text(&self) -> String {
        match *self {
            Self::Download { done, total } => {
                let percent = self.fraction().map_or(0, |f| (f * 100.0).floor() as u32);
                tr("Downloading the new version: {done} of {total} ({percent}%)")
                    .replace("{done}", &size(done))
                    .replace("{total}", &size(total))
                    .replace("{percent}", &percent.to_string())
            }
            Self::Prepare { .. } => tr("Preparing the new version…").to_owned(),
        }
    }
}

/// The last event of a download still running (the file changed less than a
/// minute ago), or None. Only the end of the file is read: it grows by a
/// line every few seconds while the download runs.
pub fn read() -> Option<Progress> {
    let mut file = std::fs::File::open(PROGRESS).ok()?;
    let meta = file.metadata().ok()?;
    if SystemTime::now()
        .duration_since(meta.modified().ok()?)
        .unwrap_or_default()
        > FRESH
    {
        return None;
    }
    file.seek(SeekFrom::Start(meta.len().saturating_sub(TAIL)))
        .ok()?;
    let mut end = Vec::new();
    file.read_to_end(&mut end).ok()?;
    parse_last(&String::from_utf8_lossy(&end))
}

/// Enough of the end of the file for its last complete line (a line is
/// about 150 bytes)
const TAIL: u64 = 4096;

/// Watches the download in the background, every second: the progress when
/// it changes, None when the download ends. Nothing while nothing changes,
/// so that the window is not drawn again for nothing. With `detailed`
/// false, only when a download starts or ends (the page that shows the bar
/// is not open). Starts with the progress, when a download runs.
pub fn watch(detailed: &bool) -> impl Stream<Item = Option<Progress>> + use<> {
    let detailed = *detailed;
    cosmic::iced::stream::channel(1, async move |mut output| {
        let mut last = None;
        loop {
            let now = tokio::task::spawn_blocking(read).await.unwrap_or_default();
            let changed = if detailed {
                now != last
            } else {
                now.is_some() != last.is_some()
            };
            last.clone_from(&now);
            if changed && output.send(now).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    })
}

/// The last event of the file that says where the download is
pub fn parse_last(lines: &str) -> Option<Progress> {
    lines.lines().rev().find_map(parse)
}

fn parse(line: &str) -> Option<Progress> {
    let event: serde_json::Value = serde_json::from_str(line).ok()?;
    let number = |key: &str| event[key].as_u64().unwrap_or(0);
    match event["type"].as_str()? {
        "ProgressBytes" if number("bytesTotal") > 0 => Some(Progress::Download {
            done: number("bytes"),
            total: number("bytesTotal"),
        }),
        "ProgressSteps" if event["task"] != "pulling" => Some(Progress::Prepare {
            done: number("steps"),
            total: number("stepsTotal"),
        }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_event() {
        let lines = concat!(
            r#"{"type":"Start","version":"0.1"}"#,
            "\n",
            r#"{"type":"ProgressBytes","task":"pulling","bytes":500000000,"bytesTotal":2000000000,"steps":1,"stepsTotal":5}"#,
            "\n",
            r#"{"type":"ProgressBytes","task":"pulling","bytes":1500000000,"bytesTotal":2000000000,"steps":3,"stepsTotal":5}"#,
            "\n",
            r#"{"type":"ProgressByt"#,
        );
        let progress = parse_last(lines).unwrap();
        assert_eq!(
            progress,
            Progress::Download {
                done: 1_500_000_000,
                total: 2_000_000_000
            }
        );
        assert_eq!(progress.fraction(), Some(0.75));
        let steps = r#"{"type":"ProgressSteps","task":"staging","steps":1,"stepsTotal":2}"#;
        assert_eq!(
            parse_last(steps),
            Some(Progress::Prepare { done: 1, total: 2 })
        );
        // A pull tried again: still the download
        let retry = r#"{"type":"ProgressSteps","task":"pulling","id":"pull-retry","steps":1,"stepsTotal":3}"#;
        assert_eq!(
            parse_last(&format!("{lines}\n{retry}")),
            Some(Progress::Download {
                done: 1_500_000_000,
                total: 2_000_000_000
            })
        );
        assert_eq!(parse_last(""), None);
    }
}
