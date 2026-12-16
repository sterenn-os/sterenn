// Explorer's missions: the constellations and their missions, as the window
// says them to the child (the tour's catalog). Each edition of Sterenn OS
// brings the constellation of its star; their ids and titles, which the
// parents see too, are in missions_progress.rs. What lights a star is in
// missions_checks.rs.

use sterenn_apps::missions_progress::{self, CONSTELLATIONS};

/// Control Center's launcher, and COSMIC Files': a mission that needs one
/// waits until a parent allows it
pub const CONTROL_CENTER: &str = "io.github.sterenn_os.Tools";
pub const FILES: &str = "com.system76.CosmicFiles";

pub struct Constellation {
    /// The edition's star, its name, and its missions' ids and titles
    pub figure: &'static missions_progress::Figure,
    /// Tonight's sky's id of the constellation (sterenn-sky --show)
    pub sky: &'static str,
    /// Under the window's title, then once every star is lit
    pub about: &'static str,
    pub complete: &'static str,
    /// The row at the end of a child's tour
    pub tour: &'static str,
    /// The notification: how many missions are left (for one, for more),
    /// then one more sentence
    pub waiting: (&'static str, &'static str),
    pub waiting_more: &'static str,
    /// Under a mission's title: "Mission {} of 7 of the Little Bear."
    pub of: &'static str,
    pub missions: &'static [Mission],
    /// The figure: each star where it is (x towards the east, y towards
    /// the pole, in radians around the figure's middle) and how bright,
    /// in the order of the missions that light them
    pub stars: &'static [(f32, f32, f32)],
    pub lines: &'static [(usize, usize)],
    /// The star a mission lights, as the dialog names it
    pub lit: &'static [&'static str],
    /// What is left: one, more, then the same once the last star is lit,
    /// then nothing left
    pub left: [&'static str; 5],
}

pub struct Mission {
    pub reason: &'static str,
    pub symbol: &'static str,
    pub steps: &'static [Step],
    /// What lights the star
    pub waiting: &'static str,
    /// One more sentence, under one of the steps (its number, from 0)
    pub hint: (usize, &'static str),
    pub check: Check,
    /// The application the mission takes place in
    pub app: Option<&'static str>,
}

pub struct Step {
    pub words: &'static str,
    /// A button that opens the place
    pub button: Option<(&'static str, Place)>,
    /// The keys to press, as keycaps
    pub keys: &'static [&'static str],
    /// The file the words name ({}), by its name in the child's language
    pub file: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    ControlCenter,
    MissionsFolder,
}

/// What lights a mission's star (missions_checks.rs)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Picture,
    Wallpaper,
    Screenshot,
    Rename,
    Folder,
    Trash,
    Lock,
}

/// Steps' words that name a file: the name it has in the child's language
pub const MYSTERY: &str = "file name|mystery-planet";
pub const COMET: &str = "file name|comet";
pub const FOLDER: &str = "folder name|Missions";

const OPEN_CONTROL_CENTER: Step = Step {
    words: "Open Control Center.",
    button: Some(("Open Control Center", Place::ControlCenter)),
    keys: &[],
    file: None,
};
const OPEN_FOLDER: Step = Step {
    words: "Open the Missions folder, in your Documents.",
    button: Some(("Open the folder", Place::MissionsFolder)),
    keys: &[],
    file: None,
};
const fn step(words: &'static str, keys: &'static [&'static str]) -> Step {
    Step {
        words,
        button: None,
        keys,
        file: None,
    }
}
const fn on_file(words: &'static str, file: &'static str, keys: &'static [&'static str]) -> Step {
    Step {
        words,
        button: None,
        keys,
        file: Some(file),
    }
}
const SUPER: &str = "Super is the key with the Windows logo on most keyboards.";

/// The Little Bear, Polaris's: seven missions "at home"
pub const POLARIS: Constellation = Constellation {
    figure: &CONSTELLATIONS[0],
    sky: "UMi",
    about: "Polaris edition: 7 missions to feel at home on this computer. Each one lights a star of the Little Bear.",
    complete: "The Little Bear is complete. Polaris, at the tip of its tail, always shows north.",
    tour: "7 missions to feel at home on this computer. Each one lights a star.",
    waiting: (
        "{} mission is waiting for you",
        "{} missions are waiting for you",
    ),
    waiting_more: "Learn to feel at home on this computer. A mission takes two or three minutes.",
    of: "Mission {} of 7 of the Little Bear.",
    missions: &[
        Mission {
            reason: "So that everyone knows it is you.",
            symbol: "avatar-default-symbolic",
            steps: &[
                OPEN_CONTROL_CENTER,
                step("In “Your picture”, press “Change…”.", &[]),
                step("Click the picture you like.", &[]),
            ],
            waiting: "It lights up by itself as soon as your picture changes.",
            hint: (1, "It is the first row of the page, at the top."),
            check: Check::Picture,
            app: Some(CONTROL_CENTER),
        },
        Mission {
            reason: "A desktop to your taste.",
            symbol: "preferences-desktop-wallpaper-symbolic",
            steps: &[
                OPEN_CONTROL_CENTER,
                step("In “Wallpaper”, press “Change…”.", &[]),
                step("Click the wallpaper you like.", &[]),
            ],
            waiting: "It lights up by itself as soon as your wallpaper changes.",
            hint: (
                2,
                "A Settings window opens: the wallpapers are the small pictures in it.",
            ),
            check: Check::Wallpaper,
            app: Some(CONTROL_CENTER),
        },
        Mission {
            reason: "To show what you see.",
            symbol: "camera-photo-symbolic",
            steps: &[
                step(
                    "Press Super, Shift and S together.",
                    &["Super", "Shift", "S"],
                ),
                step("In the bar that shows, press “Capture”.", &[]),
            ],
            waiting: "It lights up by itself as soon as the picture is in your Pictures.",
            hint: (0, SUPER),
            check: Check::Screenshot,
            app: None,
        },
        Mission {
            reason: "A clear name helps to find a file again.",
            symbol: "document-edit-symbolic",
            steps: &[
                OPEN_FOLDER,
                on_file("Click once on the file “{}”.", MYSTERY, &[]),
                step("Press F2, type Saturn, then press Enter.", &["F2", "Enter"]),
            ],
            waiting: "It lights up by itself as soon as the file is called Saturn.",
            hint: (2, "You can also right-click the file and choose “Rename…”."),
            check: Check::Rename,
            app: Some(FILES),
        },
        Mission {
            reason: "So that everything has its place.",
            symbol: "folder-new-symbolic",
            steps: &[
                OPEN_FOLDER,
                step(
                    "Right-click an empty spot, choose “New folder…” and call it Planets.",
                    &[],
                ),
                step("Drag the planet’s picture onto the Planets folder.", &[]),
            ],
            waiting: "It lights up by itself as soon as the planet is in a folder.",
            hint: (
                2,
                "Keep the mouse button pressed on the picture, move it onto the folder, then let go.",
            ),
            check: Check::Folder,
            app: Some(FILES),
        },
        Mission {
            reason: "Nothing is lost right away.",
            symbol: "user-trash-symbolic",
            steps: &[
                OPEN_FOLDER,
                on_file("Click once on “{}” and press Delete.", COMET, &["Delete"]),
                step(
                    "Open the Trash in the list on the left, right-click the comet and choose “Restore from trash”.",
                    &[],
                ),
            ],
            waiting: "It lights up by itself as soon as the comet is back in its folder.",
            hint: (
                2,
                "The Trash keeps what you delete until someone empties it.",
            ),
            check: Check::Trash,
            app: Some(FILES),
        },
        Mission {
            reason: "So that nobody touches it.",
            symbol: "system-lock-screen-symbolic",
            steps: &[
                step("Press Super and Escape together.", &["Super", "Escape"]),
                step("Type your password, then press Enter, to come back.", &[]),
            ],
            waiting: "It lights up by itself when you come back.",
            hint: (
                1,
                "Nothing closes: your windows wait for you behind the lock.",
            ),
            check: Check::Lock,
            app: None,
        },
    ],
    // From the bowl to the tip of the tail: Kochab, Pherkad, η, ζ, ε,
    // Yildun, Polaris
    stars: &[
        (0.0815, -0.0811, 2.1),
        (0.0533, -0.1293, 3.0),
        (-0.0188, -0.0647, 4.9),
        (0.0147, -0.0293, 4.3),
        (-0.0276, 0.047, 4.2),
        (-0.0234, 0.1284, 4.4),
        (-0.0049, 0.1952, 2.0),
    ],
    lines: &[(0, 1), (1, 2), (2, 3), (3, 0), (3, 4), (4, 5), (5, 6)],
    lit: &[
        "Kochab",
        "Pherkad",
        "The 3rd star of the Little Bear",
        "The 4th star of the Little Bear",
        "The 5th star of the Little Bear",
        "Yildun",
        "Polaris",
    ],
    left: [
        "1 more to reach Polaris.",
        "{} more to reach Polaris.",
        "1 more to complete the Little Bear.",
        "{} more to complete the Little Bear.",
        "The Little Bear is complete.",
    ],
};

/// The constellations, the edition's first; the others stay when a new
/// edition comes
pub const ALL: &[&Constellation] = &[&POLARIS];

/// The words the window says that a constellation holds, for the
/// translation check (star names are not translated)
pub fn texts() -> Vec<&'static str> {
    let mut texts = vec![MYSTERY, COMET, FOLDER, "Saturn", SUPER];
    for constellation in ALL {
        texts.extend([
            constellation.figure.name,
            constellation.about,
            constellation.complete,
            constellation.tour,
            constellation.waiting.0,
            constellation.waiting.1,
            constellation.waiting_more,
            constellation.of,
        ]);
        texts.extend(
            constellation
                .figure
                .missions
                .iter()
                .map(|(_, title)| *title),
        );
        texts.extend(constellation.left);
        texts.extend(
            constellation
                .lit
                .iter()
                .filter(|name| name.contains(' '))
                .copied(),
        );
        for mission in constellation.missions {
            texts.extend([mission.reason, mission.waiting, mission.hint.1]);
            for step in mission.steps {
                texts.push(step.words);
                texts.extend(step.button.map(|(label, _)| label));
            }
        }
    }
    let mut seen = std::collections::BTreeSet::new();
    texts.retain(|text| seen.insert(*text));
    texts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mission_has_its_star() {
        for constellation in ALL {
            let count = constellation.missions.len();
            assert_eq!(constellation.figure.missions.len(), count);
            assert_eq!(constellation.stars.len(), count);
            assert_eq!(constellation.lit.len(), count);
            for (a, b) in constellation.lines {
                assert!(*a < count && *b < count);
            }
            for mission in constellation.missions {
                assert!(mission.hint.0 < mission.steps.len());
                // The first step is where to start: at most one button
                assert!(
                    mission
                        .steps
                        .iter()
                        .skip(1)
                        .all(|step| step.button.is_none())
                );
            }
        }
        assert!(
            CONSTELLATIONS
                .iter()
                .all(|figure| ALL.iter().any(|c| c.figure.star == figure.star))
        );
    }
}
