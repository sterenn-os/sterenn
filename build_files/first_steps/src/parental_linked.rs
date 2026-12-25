// Parental controls: the computers linked to this one (parental_links.rs),
// as the windows show them. Their names, when the link service last saw
// them, the lists of their children with the requests waiting, and the
// answers given from here that have not reached them yet.

use super::*;
use parental_requests::Asked;
use sterenn_apps::parental_links::{self, Child, Given, List};

const WEEK: i64 = 7 * 24 * 3600;

/// A linked computer
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Computer {
    pub(super) id: String,
    pub(super) name: String,
    /// The last exchange with it, and when it last got this computer's
    /// list (seconds since 1970)
    pub(super) seen: Option<u64>,
    pub(super) delivered: Option<u64>,
    /// It no longer knows this computer (unlinked there), or speaks a
    /// newer version of the link
    pub(super) refused: bool,
    pub(super) newer: bool,
}

impl Computer {
    /// Why the link no longer works, for a parent to settle (None: it
    /// does, or the computer is only off or away)
    pub(super) fn trouble(&self) -> Option<String> {
        if self.refused {
            Some(tr("Unlinked on that computer. Unlink it here too.").to_owned())
        } else if self.newer {
            Some(fill(
                tr("Update this computer to keep the link with “{}”."),
                &self.name,
            ))
        } else {
            None
        }
    }

    /// Not seen for more than a week: put away, or unlinked while this one
    /// was off
    pub(super) fn silent(&self, now: &Now) -> bool {
        self.seen
            .is_some_and(|seen| now.unix - i64::try_from(seen).unwrap_or(now.unix) > WEEK)
    }
}

/// What the windows know of the linked computers
#[derive(Clone, Debug, Default)]
pub(super) struct Linked {
    pub(super) computers: Vec<Computer>,
    /// Their lists of children, as they last sent them
    pub(super) lists: Vec<List>,
    pub(super) given: Vec<Given>,
    /// The children's pictures, by face
    pub(super) faces: BTreeMap<String, widget::image::Handle>,
}

/// A linked computer's request waiting for an answer from here
pub(super) struct Waiting<'a> {
    pub(super) computer: &'a str,
    pub(super) link: &'a str,
    pub(super) child: &'a Child,
    pub(super) asked: &'a Asked,
}

impl Linked {
    /// Read in the background, with the accounts and the children's
    /// pictures (a parent who is not an administrator reads what the helper
    /// handed over)
    pub(super) fn read_with_pictures() -> Linked {
        let mut linked = Linked::read();
        for picture in linked
            .lists
            .iter()
            .flat_map(|list| &list.children)
            .map(|child| child.picture.as_deref().unwrap_or(DEFAULT_FACE))
        {
            if !linked.faces.contains_key(picture)
                && let Some(handle) = style::round_picture(&Path::new(FACES).join(picture), 192)
            {
                linked.faces.insert(picture.to_owned(), handle);
            }
        }
        linked
    }

    /// The same without the pictures (a session's agent)
    pub(super) fn read() -> Linked {
        let peers = parental_links::load_peers();
        if peers.is_empty() {
            return Linked::default();
        }
        let status = parental_links::load_status();
        let computers = peers
            .into_iter()
            .map(|peer| {
                let seen = status.get(&peer.id).cloned().unwrap_or_default();
                Computer {
                    name: seen.name.unwrap_or(peer.name),
                    id: peer.id,
                    seen: seen.seen,
                    delivered: seen.delivered,
                    refused: seen.refused,
                    newer: seen.newer,
                }
            })
            .collect();
        Linked {
            computers,
            lists: parental_links::load_remote(),
            given: parental_links::load_given(),
            faces: BTreeMap::new(),
        }
    }

    /// The same, none while the time is not known
    pub(super) fn waiting_at(&self, now: Option<&Now>) -> Vec<Waiting<'_>> {
        now.map_or(Vec::new(), |now| self.waiting(now))
    }

    /// The requests that wait for an answer from here, the oldest first
    pub(super) fn waiting(&self, now: &Now) -> Vec<Waiting<'_>> {
        parental_links::waiting(&self.lists, &self.given, now)
            .into_iter()
            .map(|remote| Waiting {
                computer: self
                    .computers
                    .iter()
                    .find(|computer| computer.id == remote.list.id)
                    .map_or(remote.list.name.as_str(), |computer| computer.name.as_str()),
                link: &remote.list.id,
                child: remote.child,
                asked: remote.asked,
            })
            .collect()
    }

    /// The computers that got this computer's list since then (seconds
    /// since 1970)
    pub(super) fn reached_since(&self, unix: u64) -> Vec<&Computer> {
        self.computers
            .iter()
            .filter(|computer| computer.delivered.is_some_and(|at| at >= unix))
            .collect()
    }

    /// The computers that a request can still go to
    pub(super) fn working(&self) -> Vec<&Computer> {
        self.computers
            .iter()
            .filter(|computer| computer.trouble().is_none())
            .collect()
    }

    /// The children of a linked computer, as its list names them
    pub(super) fn children_of(&self, id: &str) -> Vec<String> {
        self.lists
            .iter()
            .filter(|list| list.id == id)
            .flat_map(|list| &list.children)
            .map(|child| child.name.clone())
            .collect()
    }

    /// A child's picture, at the size asked
    pub(super) fn picture<'a>(&self, child: &Child, size: u16) -> Element<'a, Message> {
        match self
            .faces
            .get(child.picture.as_deref().unwrap_or(DEFAULT_FACE))
        {
            Some(handle) => widget::image(handle.clone())
                .width(size)
                .height(size)
                .into(),
            None => widget::icon::from_name("avatar-default-symbolic")
                .size(size)
                .into(),
        }
    }
}

/// When a linked computer was last seen: "Seen just now", "Seen today at
/// 16:42", "Seen yesterday at 22:10", "Seen 3 days ago"
pub(super) fn seen_words(seen: Option<u64>, now: &Now) -> String {
    let Some(seen) = seen else {
        return tr("Not seen yet").to_owned();
    };
    let ago = now.unix - i64::try_from(seen).unwrap_or(now.unix);
    if ago < 120 {
        return tr("Seen just now").to_owned();
    }
    let day = now.minute_of(now.unix - ago).div_euclid(24 * 60);
    let clock = now.clock_of(now.unix - ago);
    match day {
        0.. => fill(tr("Seen today at {}"), &clock),
        -1 => fill(tr("Seen yesterday at {}"), &clock),
        -6..=-2 => fill(
            crate::i18n::tr_n("Seen {} day ago", "Seen {} days ago", day.unsigned_abs()),
            &day.unsigned_abs().to_string(),
        ),
        _ => tr("Not seen for more than a week").to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saturday 2026-12-19 at 18:00
    fn now() -> Now {
        Now {
            date: "2026-12-19".to_owned(),
            minute: 18 * 60,
            weekday: 6,
            unix: 1_800_000_000,
        }
    }

    #[test]
    fn a_link_that_no_longer_works_is_told_from_a_computer_that_is_off() {
        let computer = |refused, newer, seen| Computer {
            id: "0123456789abcdef".to_owned(),
            name: "Office".to_owned(),
            seen,
            delivered: None,
            refused,
            newer,
        };
        let week = u64::try_from(now().unix - WEEK).unwrap();
        let linked = Linked {
            computers: vec![
                computer(true, false, None),
                computer(false, true, None),
                computer(false, false, Some(week - 1)),
            ],
            ..Linked::default()
        };
        let [refused, newer, away] = linked.computers.as_slice() else {
            panic!();
        };
        assert!(
            refused
                .trouble()
                .is_some_and(|said| said.starts_with("Unlinked"))
        );
        assert!(
            newer
                .trouble()
                .is_some_and(|said| said.starts_with("Update"))
        );
        assert_eq!(linked.working(), [away]);
        assert!(away.silent(&now()) && !refused.silent(&now()));
        assert!(!computer(false, false, Some(week)).silent(&now()));
    }

    #[test]
    fn says_when_a_computer_was_last_seen() {
        let now = now();
        let ago = |minutes: i64| u64::try_from(now.unix - minutes * 60).ok();
        assert_eq!(seen_words(None, &now), "Not seen yet");
        assert_eq!(seen_words(ago(1), &now), "Seen just now");
        assert_eq!(seen_words(ago(78), &now), "Seen today at 16:42");
        assert_eq!(
            seen_words(ago(18 * 60 + 5), &now),
            "Seen yesterday at 23:55"
        );
        assert_eq!(seen_words(ago(3 * 24 * 60), &now), "Seen 3 days ago");
        assert_eq!(
            seen_words(ago(9 * 24 * 60), &now),
            "Not seen for more than a week"
        );
    }
}
