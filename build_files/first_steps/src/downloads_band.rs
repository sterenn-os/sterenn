// The band at the foot of the menu, above the room on the disk: every
// download under way together (the speed, how far they got, how many run,
// wait or are paused, the time left), the same on every page. A click on
// it shows All downloads. Without the menu (a narrow window), the page's
// own figures go under its title instead (`summary`).

use crate::downloads_client::Line;
use crate::downloads_words::{of, percent, time_left};
use crate::{App, Message};
use cosmic::iced::core::text::Wrapping;
use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, text};
use cosmic::{Apply, Element, cosmic_theme, theme};
use sterenn_apps::downloads_list::{State, step};
use sterenn_apps::i18n::{fill, tr};
use sterenn_apps::{style, units};

pub const TEXTS: &[&str] = &[
    // Instead of the speed, when every download waits for the network
    "No connection",
    // Instead of the speed, when every download waits for room on the disk
    "No room left",
    // Only with "Also send torrent pieces": {} is a speed ("25 kB/s")
    "Sending to others: {}",
];

/// The downloads under way, together
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Overall {
    pub running: usize,
    /// Waiting for their turn or for the connection
    pub waiting: usize,
    pub offline: usize,
    pub paused: usize,
    pub full: usize,
    /// What arrived and the whole, of the lines whose size is known
    pub got: u64,
    pub size: u64,
    /// What is still to come of the lines that move (not the paused ones)
    pub left: u64,
    /// Some line that moves has no size yet: no time left can be said
    pub unknown: bool,
    /// The lines' own speeds, added, and what torrents send to others
    pub speed: u64,
    pub sending: u64,
}

impl Overall {
    pub fn of<'a>(lines: impl IntoIterator<Item = &'a Line>) -> Overall {
        let mut overall = Overall::default();
        for line in lines {
            let item = &line.item;
            match item.state {
                State::Running => overall.running += 1,
                State::Waiting => overall.waiting += 1,
                State::Offline => {
                    overall.waiting += 1;
                    // A site that asked to slow down is not the network
                    overall.offline += usize::from(item.step != step::SLOW);
                }
                State::Paused => overall.paused += 1,
                State::Full => overall.full += 1,
                // Done, failed or expired: nothing more comes by itself
                _ => continue,
            }
            if item.state == State::Running {
                overall.speed += item.speed;
                overall.sending += item.torrent.as_ref().map_or(0, |torrent| torrent.sending);
            }
            let moves = item.state != State::Paused;
            match item.size {
                Some(size) if size > 0 => {
                    overall.got += item.got.min(size);
                    overall.size += size;
                    if moves {
                        overall.left += size.saturating_sub(item.got);
                    }
                }
                _ => overall.unknown |= moves,
            }
        }
        overall
    }

    pub fn is_empty(&self) -> bool {
        self.running + self.waiting + self.paused + self.full == 0
    }

    /// How far everything got, from 0 to 1
    fn share(&self) -> f32 {
        if self.size == 0 {
            return 0.0;
        }
        (self.got as f64 / self.size as f64).clamp(0.0, 1.0) as f32
    }

    /// The large figure: the speed while something downloads, else what
    /// holds everything
    fn figure(&self, speed: u64) -> String {
        if self.running > 0 || self.waiting > self.offline {
            fill(tr("{}/s"), &units::size(speed))
        } else if self.offline > 0 {
            tr("No connection").to_owned()
        } else if self.full > 0 {
            tr("No room left").to_owned()
        } else {
            tr("Paused").to_owned()
        }
    }

    /// "Downloading: 3 · Waiting: 1 · Paused: 1"
    pub fn counts(&self) -> String {
        let mut parts = Vec::new();
        if self.running > 0 {
            parts.push(fill(tr("Downloading: {}"), &self.running.to_string()));
        }
        if self.waiting > 0 {
            parts.push(fill(tr("Waiting: {}"), &self.waiting.to_string()));
        }
        if self.paused > 0 {
            parts.push(fill(tr("Paused: {}"), &self.paused.to_string()));
        }
        parts.join(" · ")
    }

    /// The same in the menu's width: a symbol before each number
    fn marks<'a>(&self) -> Element<'a, Message> {
        let marks = [
            ("folder-download-symbolic", self.running),
            ("preferences-system-time-symbolic", self.waiting),
            ("media-playback-pause-symbolic", self.paused),
        ];
        let mut row = widget::row::with_capacity(6)
            .spacing(theme::spacing().space_xxs)
            .align_y(Alignment::Center);
        for (symbol, count) in marks.into_iter().filter(|(_, count)| *count > 0) {
            row = row
                .push(style::symbol(symbol, 16))
                .push(style::dim_caption(count.to_string()));
        }
        row.into()
    }

    /// The time left for everything that moves, at this speed (the files
    /// that wait count too: they come after)
    pub fn time(&self, speed: u64) -> Option<u64> {
        (self.running > 0 && speed > 0 && !self.unknown && self.left > 0).then(|| self.left / speed)
    }

    /// "40% · 2.0 GB of 4.9 GB", as a line's figures. Empty when no size
    /// is known
    fn progress(&self) -> String {
        if self.size == 0 {
            return String::new();
        }
        format!(
            "{} · {}",
            percent(self.got as f64 / self.size as f64),
            of(self.got, self.size)
        )
    }
}

/// The band, while something is under way
pub(crate) fn band(app: &App) -> Option<Element<'_, Message>> {
    let overall = Overall::of(app.lines());
    if overall.is_empty() {
        return None;
    }
    let cosmic_theme::Spacing {
        space_xxs,
        space_s,
        space_m,
        ..
    } = theme::spacing();
    // The lines' speeds added, as they show them (each is already the
    // engine's average over a few seconds)
    let speed = overall.speed;
    let words = |words: String| {
        style::dim_caption(words)
            .wrapping(Wrapping::Word)
            .width(Length::Fill)
    };
    // The figures under the bar as on a line (docs/interface.md), each on
    // a line of its own so that none is cut in two. A line with nothing to
    // say keeps its room, so that the speed does not move
    let mut column = widget::column::with_capacity(5)
        .spacing(space_xxs)
        .push(text::title3(overall.figure(speed)).wrapping(Wrapping::Word))
        .push(
            widget::progress_bar::determinate_linear(overall.share())
                .width(Length::Fill)
                .girth(4),
        );
    let time = overall.time(speed).map(time_left).unwrap_or_default();
    column = column
        .push(words(overall.progress()))
        .push(words(time))
        .push(overall.marks());
    if overall.sending > 0 {
        column = column.push(words(fill(
            tr("Sending to others: {}"),
            &fill(tr("{}/s"), &units::size(overall.sending)),
        )));
    }
    // Its words line up with the room on the disk below. Its light under
    // the pointer is as wide as the menu's
    let inset = space_m.saturating_sub(space_xxs);
    let band = widget::button::custom(column.width(Length::Fill))
        .padding([space_xxs, inset])
        .width(Length::Fill)
        .class(style::list_row_style())
        .name(tr("All downloads"))
        .description(overall.counts())
        .on_press(Message::ShowAll)
        .apply(widget::container)
        .padding([space_s, space_xxs, 0, space_xxs]);
    Some(band.into())
}

/// Under a page's title when the menu is hidden: its own downloads under
/// way, with their speed ("12.4 MB/s · Downloading: 3 · Waiting: 1 · about
/// 5 min left"). Empty when nothing is
pub(crate) fn summary(lines: &[&Line]) -> String {
    let overall = Overall::of(lines.iter().copied());
    let mut parts = Vec::new();
    if overall.running > 0 {
        parts.push(fill(tr("{}/s"), &units::size(overall.speed)));
    }
    let counts = overall.counts();
    if !counts.is_empty() {
        parts.push(counts);
    }
    if let Some(seconds) = overall.time(overall.speed) {
        parts.push(time_left(seconds));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use sterenn_apps::downloads_list::Item;
    use sterenn_apps::i18n::language;

    fn line(state: State, got: u64, size: Option<u64>, speed: u64) -> Line {
        let mut item = Item::new(1, "https://example.org/file.iso", Path::new("/d"), 0);
        item.state = state;
        item.got = got;
        item.size = size;
        item.speed = speed;
        Line {
            item,
            gone: false,
            thumbnail: None,
        }
    }

    #[test]
    fn everything_together() {
        let lines = [
            line(State::Running, 400, Some(1_000), 100),
            line(State::Running, 0, Some(500), 50),
            line(State::Waiting, 0, Some(600), 0),
            line(State::Paused, 200, Some(900), 0),
            line(State::Done, 700, Some(700), 0),
            line(State::Failed, 10, Some(5_000), 0),
        ];
        let overall = Overall::of(&lines);
        assert_eq!(
            (overall.running, overall.waiting, overall.paused),
            (2, 1, 1)
        );
        assert_eq!(
            (overall.got, overall.size, overall.speed),
            (600, 3_000, 150)
        );
        // The paused file does not move: its 700 bytes are not waited for
        assert_eq!(overall.left, 600 + 500 + 600);
        assert_eq!(overall.time(150), Some(11));
        assert!(!overall.is_empty());
        assert!(Overall::of(&lines[4..]).is_empty());
        if sterenn_core::host::in_english(language()) {
            assert_eq!(overall.counts(), "Downloading: 2 · Waiting: 1 · Paused: 1");
            assert_eq!(overall.figure(150), "150\u{a0}B/s");
        }
    }

    #[test]
    fn what_holds_everything() {
        let offline = Overall::of(&[line(State::Offline, 0, Some(10), 0)]);
        let full = Overall::of(&[line(State::Full, 0, Some(10), 0)]);
        let paused = Overall::of(&[line(State::Paused, 0, Some(10), 0)]);
        let unknown = Overall::of(&[line(State::Running, 50, None, 10)]);
        let mut slow = line(State::Offline, 0, Some(10), 0);
        slow.item.step = step::SLOW.to_owned();
        let slow = Overall::of(&[slow]);
        assert_eq!((slow.waiting, slow.offline), (1, 0));
        // No size: no time left, and nothing to show of the whole
        assert_eq!(unknown.time(10), None);
        assert_eq!(unknown.share(), 0.0);
        assert_eq!(offline.time(10), None);
        if sterenn_core::host::in_english(language()) {
            assert_eq!(offline.figure(0), "No connection");
            assert_eq!(full.figure(0), "No room left");
            assert_eq!(paused.figure(0), "Paused");
            assert_eq!(unknown.progress(), "");
            let one = Overall::of(&[line(State::Running, 400, Some(1_000), 100)]);
            assert_eq!(one.progress(), "40% · 400\u{a0}B of 1.0\u{a0}kB");
        }
    }
}
