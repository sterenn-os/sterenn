// Explorer's missions: how far a child got. The child's window keeps it in
// its own state file (missions.rs). The parental controls' service copies
// what parents may see of it to its own folder (parental_session.rs), and
// the child's page in Parental controls reads that copy.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The child's file, under its home folder
pub const STATE: &str = ".local/state/sterenn/missions.json";
/// The largest one read, in bytes: a few hundred are written
pub const MOST: u64 = 16 * 1024;

/// A constellation of the missions
pub struct Figure {
    /// The edition's star
    pub star: &'static str,
    pub name: &'static str,
    /// The missions' ids and titles, in their order. The rest of what the
    /// child reads is in missions_data.rs
    pub missions: &'static [(&'static str, &'static str)],
    /// What the child's page in Parental controls says of one star lit,
    /// then of more. Each constellation has its own sentences, so that each
    /// language can put the name in its own words
    pub lit: [&'static str; 2],
}

pub const CONSTELLATIONS: &[Figure] = &[Figure {
    star: "Polaris",
    name: "The Little Bear",
    missions: &[
        ("polaris-1", "Choose your profile picture"),
        ("polaris-2", "Change your wallpaper"),
        // (the tour's own row says it to an adult)
        ("polaris-3", "mission|Take a screenshot"),
        ("polaris-4", "Rename a file"),
        ("polaris-5", "Put a file in a folder"),
        ("polaris-6", "Rescue a file from the trash"),
        ("polaris-7", "Lock your session"),
    ],
    lit: [
        "1 star out of {total} of the Little Bear. Last mission completed: {}.",
        "{done} stars out of {total} of the Little Bear. Last mission completed: {}.",
    ],
}];

/// The constellation of an edition (its star's name), else the newest one
pub fn figure_of(edition: Option<&str>) -> &'static Figure {
    CONSTELLATIONS
        .iter()
        .find(|figure| Some(figure.star) == edition)
        .unwrap_or(&CONSTELLATIONS[CONSTELLATIONS.len() - 1])
}

/// The missions completed: their ids, each with when (unix time)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub done: BTreeMap<&'static str, i64>,
}

impl Progress {
    /// The missions completed of the constellation of this edition's star,
    /// and how many it has
    pub fn of(&self, edition: &str) -> (usize, usize) {
        let Some(figure) = CONSTELLATIONS.iter().find(|figure| figure.star == edition) else {
            return (0, 0);
        };
        let done = figure
            .missions
            .iter()
            .filter(|(id, _)| self.done.contains_key(id))
            .count();
        (done, figure.missions.len())
    }

    /// The mission completed last (the one further on, on the same second)
    pub fn last(&self) -> Option<&'static str> {
        let order = |id: &str| known().position(|known| known == id).unwrap_or(0);
        self.done
            .iter()
            .max_by_key(|(id, when)| (**when, order(id)))
            .map(|(id, _)| *id)
    }

    /// The file the parental service keeps: only what is known, as the
    /// child's file says it
    pub fn to_json(&self) -> String {
        let done: serde_json::Map<String, serde_json::Value> = self
            .done
            .iter()
            .map(|(id, when)| ((*id).to_owned(), (*when).into()))
            .collect();
        serde_json::json!({"v": 1, "done": done}).to_string()
    }
}

fn known() -> impl Iterator<Item = &'static str> {
    CONSTELLATIONS
        .iter()
        .flat_map(|figure| figure.missions.iter().map(|(id, _)| *id))
}

/// A mission's title, for the parents (None: not one known)
pub fn title(id: &str) -> Option<&'static str> {
    CONSTELLATIONS
        .iter()
        .flat_map(|figure| figure.missions.iter())
        .find(|(known, _)| *known == id)
        .map(|(_, title)| *title)
}

/// What a file says (the child's, or the service's copy): the missions it
/// knows only, whatever else it holds
pub fn progress(text: &str) -> Progress {
    let value: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let mut progress = Progress::default();
    if let Some(done) = value.get("done").and_then(|done| done.as_object()) {
        for (id, when) in done {
            if let (Some(id), Some(when)) = (known().find(|known| known == id), when.as_i64()) {
                progress.done.insert(id, when);
            }
        }
    }
    progress
}

/// The service's copy for an account, readable by the parents
pub fn summary_path(user: &str) -> PathBuf {
    crate::parental_rules::state_dir().join(format!("{user}.missions"))
}

/// What the parents see of a child (nothing started: empty)
pub fn summary(user: &str) -> Progress {
    std::fs::read_to_string(summary_path(user))
        .map(|text| progress(&text))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_missions_it_knows() {
        let text = r#"{"v":1,"opened":true,"done":{"polaris-4":1765720000,
            "polaris-1":1765710000,"other-1":1765730000,"polaris-2":"yes"},
            "marks":{"polaris-6":"gone"}}"#;
        let seen = progress(text);
        assert_eq!(seen.done.len(), 2);
        assert_eq!(seen.of("Polaris"), (2, 7));
        assert_eq!(seen.last(), Some("polaris-4"));
        // The service's copy reads the same
        assert_eq!(progress(&seen.to_json()), seen);
        // Nothing, or anything but JSON
        assert_eq!(progress("").of("Polaris"), (0, 7));
        assert_eq!(progress("[1, 2]").last(), None);
        assert_eq!(seen.of("Arcturus"), (0, 0));
    }

    #[test]
    fn last_on_the_same_second_is_the_one_further_on() {
        let seen = progress(r#"{"done":{"polaris-3":5,"polaris-2":5}}"#);
        assert_eq!(seen.last(), Some("polaris-3"));
        let seen = progress(r#"{"done":{"polaris-1":5,"polaris-2":5}}"#);
        assert_eq!(seen.last(), Some("polaris-2"));
    }

    #[test]
    fn what_the_parents_see() {
        let host = crate::host::Host::new("missions-summary");
        assert_eq!(summary("lea"), Progress::default());
        host.write(
            &format!("{}/lea.missions", crate::parental_rules::STATE_DIR),
            r#"{"v":1,"done":{"polaris-4":1765720000}}"#,
        );
        let seen = summary("lea");
        assert_eq!(seen.of("Polaris"), (1, 7));
        assert_eq!(seen.last().and_then(title), Some("Rename a file"));
        assert_eq!(title("other-1"), None);
        // An edition without its own constellation: the newest
        assert_eq!(figure_of(None).star, "Polaris");
        assert_eq!(figure_of(Some("Arcturus")).star, "Polaris");
    }
}
