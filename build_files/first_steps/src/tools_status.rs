// Control Center: what each row of the themes' pages says, and what needs
// attention, in plain words, for the card at
// the top of The essentials (overview_status.rs, tools_menu.rs): one alert
// for each row that warns, the most urgent first, each with the button
// that deals with it. The pages that know say it: overview.rs for the
// backups and the disk space, Update for the system and the devices,
// Repair for the apps. Before its page is read, a row that warns from what
// it said last time has the alert it had then (kept with the rows,
// overview_kept.rs).

use super::*;
use crate::i18n::tr_n;
use overview::Alert;

pub const TEXTS: &[&str] = &[
    "The disk is almost full: {} free",
    "Free up space removes what is unused. Your files stay.",
    "This computer stays on the version you chose, without updates.",
    "Open Update to see why.",
    "An app that comes with Sterenn OS was removed",
    "{} app that comes with Sterenn OS was removed",
    "{} apps that come with Sterenn OS were removed",
    "Repair puts them back in one click.",
    "Repair puts it back in one click.",
    "A drawing tablet is not recognized",
    "OpenTabletDriver may know it.",
    "NVIDIA’s driver waits for your OK",
    "Allow it once, then follow the blue screen at the next restart.",
    "A disk did not open at startup",
    "Other disks tells which one, and why.",
];

impl App {
    /// What a tool's row says: the parts of the pages that know
    pub(super) fn summary(&self, tool: Tool) -> Summary {
        // (a child's Parental controls, the trial session's updates...)
        if !tools_account::offered(tool) {
            return Summary::Hidden;
        }
        match tool {
            // (what Check now and Download do, said where they were pressed)
            Tool::Update => match self.updates.working() {
                Some(caption) => Summary::Working(caption),
                None => match self.updates.found() {
                    Some(found) => Summary::Says(found.to_owned()),
                    None => self
                        .overview
                        .update_summary(self.updates.system(), self.details),
                },
            },
            Tool::Space if self.maintenance.cleaning() => {
                Summary::Working(tr("Cleaning up…").to_owned())
            }
            Tool::Backup | Tool::Space => self.overview.summary(tool),
            Tool::Rollback => match self.updates.changing(updates_page::Part::Rollback) {
                Some(caption) => Summary::Working(caption),
                None => self
                    .updates
                    .previous()
                    .and_then(when::back_to)
                    .map_or(Summary::Unknown, Summary::Says),
            },
            Tool::Repair => match self.maintenance.missing() {
                0 => Summary::Unknown,
                count => Summary::Warns(fill(
                    tr_n(
                        "{} app removed. Put it back?",
                        "{} apps removed. Put them back?",
                        count as u64,
                    ),
                    &count.to_string(),
                )),
            },
            Tool::WebApps => self
                .webapps
                .summary()
                .map_or(Summary::Unknown, Summary::Says),
            Tool::Advanced => self
                .updates
                .changing(updates_page::Part::Advanced)
                .map_or(Summary::Unknown, Summary::Working),
            Tool::Help | Tool::Picture | Tool::Phone => Summary::Unknown,
            Tool::RemoteHelp => self.remote.summary(),
            // For every adult, when the app is there (tools_account::offered).
            // A parent sees the children's requests waiting
            Tool::Parental => {
                if !std::path::Path::new(PARENTAL).is_file() {
                    return Summary::Hidden;
                }
                match self.overview.requests() {
                    0 => Summary::Unknown,
                    count => Summary::Warns(fill(
                        tr_n(
                            "{} request from your children",
                            "{} requests from your children",
                            count as u64,
                        ),
                        &count.to_string(),
                    )),
                }
            }
            _ => self.more.summary(more_part(tool)),
        }
    }

    /// Whether what a tool's row says was read since the window opened
    pub(super) fn tile_read(&self, tool: Tool) -> bool {
        match tool {
            Tool::Update => self.updates.system().is_some() && self.overview.firmware_read(),
            Tool::Backup | Tool::Space => self.overview.is_read(),
            Tool::Rollback => self.updates.system().is_some(),
            Tool::Repair => self.maintenance.is_read(),
            // (the same words, whatever is read, or read before the first
            // frame)
            Tool::Apps
            | Tool::Transfer
            | Tool::Phone
            | Tool::WebApps
            | Tool::Parental
            | Tool::Picture
            | Tool::Help
            | Tool::RemoteHelp
            | Tool::Advanced => true,
            _ => self.more.is_read(),
        }
    }

    /// What a tool's row shows as the window opens: what it says once
    /// read, until then what it said last time (overview.rs)
    pub(super) fn tile(&self, tool: Tool) -> Summary {
        let kept = self.kept.tiles.iter().find(|(kept, _)| *kept == tool);
        overview::tile_shown(
            self.summary(tool),
            self.tile_read(tool),
            kept.map(|(_, summary)| summary),
        )
    }

    /// Once every row was read, what they say and what needs attention is
    /// kept for the next window (only when it changed)
    pub(super) fn keep_tiles(&mut self) {
        let tools = tools_menu::rows;
        if !tools().all(|tool| self.tile_read(tool)) {
            return;
        }
        let tiles: Vec<(Tool, Summary)> = tools().map(|tool| (tool, self.summary(tool))).collect();
        let kept = overview::Kept {
            alerts: self.ranked_alerts(&tiles),
            tiles,
        };
        if kept != self.kept {
            overview::keep(&kept);
            self.kept = kept;
        }
    }

    /// What needs attention, from the rows shown (tools_menu.rs): the most
    /// urgent first
    pub(super) fn alerts(&self, tiles: &[(Tool, Summary)]) -> Vec<Alert> {
        self.ranked_alerts(tiles)
            .into_iter()
            .map(|(_, alert)| alert)
            .collect()
    }

    /// The same, each with how urgent it is (0: the most)
    pub(super) fn ranked_alerts(&self, tiles: &[(Tool, Summary)]) -> Vec<(u8, Alert)> {
        let mut alerts: Vec<(u8, Alert)> = tiles
            .iter()
            .filter_map(|(tool, summary)| match summary {
                Summary::Warns(caption) => Some(self.alert(*tool, caption)),
                Summary::Offers(title) => Some((OFFER, offer(*tool, title))),
                _ => None,
            })
            .collect();
        alerts.sort_by_key(|(rank, _)| *rank);
        alerts
    }

    /// A row's warning in plain words, and how urgent it is (0: the most)
    fn alert(&self, tool: Tool, caption: &str) -> (u8, Alert) {
        // Not read yet: the alert of last time, as its row shows what it
        // said last time, so that the card does not change as the window
        // opens
        if !self.tile_read(tool)
            && let Some(kept) = self.kept.alerts.iter().find(|(_, kept)| kept.tool == tool)
        {
            return kept.clone();
        }
        let known = Known {
            own: self.overview.own_alert(tool),
            system: self.updates.system(),
            devices: self.overview.firmware_devices(),
            missing: self.maintenance.missing(),
        };
        alert_for(tool, caption, known)
    }
}

/// After every warning
const OFFER: u8 = 8;

/// What a row offers, on the first page
fn offer(tool: Tool, title: &str) -> Alert {
    Alert {
        tool,
        title: title.to_owned(),
        caption: match tool {
            Tool::Nvidia => tr("Faster for games and 3D. About 2 GB to download."),
            _ => tr(tool.title()),
        }
        .to_owned(),
        button: "Open",
        action: overview::Message::Go(tool),
        offer: true,
    }
}

/// What the pages know when the card is drawn
struct Known {
    /// overview.rs' own alert for the tool (the backups, the disk space)
    own: Option<Alert>,
    /// The system's version, as Update read it
    system: Option<Result<updates_status::Summary, String>>,
    /// The devices with a firmware update
    devices: Option<usize>,
    /// How many of the apps that come with Sterenn OS were removed
    missing: usize,
}

/// A row's warning in plain words, and how urgent it is (0: the most)
fn alert_for(tool: Tool, caption: &str, known: Known) -> (u8, Alert) {
    let open = |title: String, caption: &'static str| Alert {
        tool,
        title,
        caption: tr(caption).to_owned(),
        button: "Open",
        action: overview::Message::Go(tool),
        offer: false,
    };
    let found = match tool {
        // (a full disk first, the backups after what is broken)
        Tool::Space => known.own.map(|alert| (0, alert)),
        Tool::Backup => known.own.map(|alert| (5, alert)),
        Tool::Update => match known.system {
            Some(Err(_)) => Some((
                1,
                open(
                    tr("The version could not be read.").to_owned(),
                    "Open Update to see why.",
                ),
            )),
            Some(Ok(system)) if system.paused => Some((
                6,
                open(
                    tr("Updates are paused").to_owned(),
                    "This computer stays on the version you chose, without updates.",
                ),
            )),
            Some(Ok(system)) if system.health.warns() && system.staged.is_none() => {
                updates_page::health_alert(&system.health).map(|(title, caption)| {
                    (
                        1,
                        Alert {
                            tool,
                            title: title.to_owned(),
                            caption,
                            button: "Open",
                            action: overview::Message::Go(tool),
                            offer: false,
                        },
                    )
                })
            }
            Some(Ok(updates_status::Summary {
                went_back_from: Some(version),
                ..
            })) => {
                let (title, caption) = updates_page::went_back(&version);
                Some((2, open(title, caption)))
            }
            Some(Ok(_)) => match known.devices {
                Some(1) => Some((
                    6,
                    open(
                        tr("One device has an update.").to_owned(),
                        "From their makers: BIOS, SSD, dock…",
                    ),
                )),
                Some(devices) if devices > 1 => Some((
                    6,
                    open(
                        fill(
                            tr_n(
                                "{} device has an update.",
                                "{} devices have an update.",
                                devices as u64,
                            ),
                            &devices.to_string(),
                        ),
                        "From their makers: BIOS, SSD, dock…",
                    ),
                )),
                _ => None,
            },
            None => None,
        },
        Tool::Nvidia => Some((
            2,
            open(
                tr("NVIDIA’s driver waits for your OK").to_owned(),
                "Allow it once, then follow the blue screen at the next restart.",
            ),
        )),
        Tool::Disks => Some((
            3,
            open(
                tr("A disk did not open at startup").to_owned(),
                "Other disks tells which one, and why.",
            ),
        )),
        Tool::Tablet => Some((
            6,
            open(
                tr("A drawing tablet is not recognized").to_owned(),
                "OpenTabletDriver may know it.",
            ),
        )),
        Tool::Repair => match known.missing {
            0 => None,
            count => Some((
                4,
                Alert {
                    tool,
                    title: if count == 1 {
                        tr("An app that comes with Sterenn OS was removed").to_owned()
                    } else {
                        fill(
                            tr_n(
                                "{} app that comes with Sterenn OS was removed",
                                "{} apps that come with Sterenn OS were removed",
                                count as u64,
                            ),
                            &count.to_string(),
                        )
                    },
                    caption: tr(if count == 1 {
                        "Repair puts it back in one click."
                    } else {
                        "Repair puts them back in one click."
                    })
                    .to_owned(),
                    button: "Repair",
                    action: overview::Message::Go(tool),
                    offer: false,
                },
            )),
        },
        _ => None,
    };
    // A warning without words of its own, or not read yet on this computer:
    // the row's caption, and the tool's name
    found.unwrap_or_else(|| (7, open(caption.to_owned(), tool.title())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known {
            own: None,
            system: None,
            devices: None,
            missing: 0,
        }
    }

    fn system(paused: bool) -> Option<Result<updates_status::Summary, String>> {
        Some(Ok(updates_status::Summary {
            version: "45.20261127".to_owned(),
            staged: None,
            paused,
            went_back_from: None,
            health: Default::default(),
        }))
    }

    fn own(tool: Tool) -> Option<Alert> {
        Some(Alert {
            tool,
            title: "Its own words".to_owned(),
            caption: String::new(),
            button: "Open",
            action: overview::Message::Go(tool),
            offer: false,
        })
    }

    #[test]
    fn the_most_urgent_comes_first() {
        let ranks = [
            alert_for(
                Tool::Space,
                "",
                Known {
                    own: own(Tool::Space),
                    ..known()
                },
            )
            .0,
            alert_for(
                Tool::Update,
                "",
                Known {
                    system: Some(Err("no".to_owned())),
                    ..known()
                },
            )
            .0,
            alert_for(Tool::Nvidia, "", known()).0,
            alert_for(Tool::Disks, "", known()).0,
            alert_for(
                Tool::Repair,
                "",
                Known {
                    missing: 1,
                    ..known()
                },
            )
            .0,
            alert_for(
                Tool::Backup,
                "",
                Known {
                    own: own(Tool::Backup),
                    ..known()
                },
            )
            .0,
            alert_for(
                Tool::Update,
                "",
                Known {
                    system: system(true),
                    ..known()
                },
            )
            .0,
            alert_for(Tool::Update, "Checking…", known()).0,
        ];
        assert!(ranks.is_sorted(), "{ranks:?}");
        assert!(ranks[0] < ranks[1] && ranks[5] < ranks[6] && ranks[6] < ranks[7]);
    }

    #[test]
    fn updates_that_do_not_go_through_are_said() {
        use crate::updates_checked::{Checked, Health};
        let with = |health: Health| {
            alert_for(
                Tool::Update,
                "",
                Known {
                    system: Some(Ok(updates_status::Summary {
                        health,
                        ..system(false).unwrap().unwrap()
                    })),
                    ..known()
                },
            )
        };
        let since = Checked {
            month: 11,
            day: 21,
            time: "04:02".to_owned(),
            days_ago: 13,
        };
        let (rank, failing) = with(Health::Failing(Some(since)));
        assert_eq!(rank, 1);
        assert_eq!(failing.title, "Updates are not going through");
        assert_eq!(
            failing.caption,
            "The last check that went through was 13 days ago."
        );
        assert_eq!(
            with(Health::Off(None)).1.title,
            "Automatic updates are turned off"
        );
        // A version that did not start here, in the words of Go back's page
        let (rank, went_back) = alert_for(
            Tool::Update,
            "",
            Known {
                system: Some(Ok(updates_status::Summary {
                    went_back_from: Some("45.20261224".to_owned()),
                    ..system(false).unwrap().unwrap()
                })),
                devices: Some(1),
                ..known()
            },
        );
        assert_eq!(rank, 2);
        assert_eq!(
            (went_back.title.as_str(), went_back.caption.as_str()),
            (
                "The version of December 24 (F45.20261224) is set aside",
                "It never showed the login screen: this computer went back."
            )
        );
        // Fine or not checked yet: only the tile's own caption, if it warns
        assert_eq!(with(Health::NotYet).0, 7);
    }

    #[test]
    fn removed_apps_are_counted() {
        let one = alert_for(
            Tool::Repair,
            "",
            Known {
                missing: 1,
                ..known()
            },
        )
        .1;
        assert_eq!(one.title, "An app that comes with Sterenn OS was removed");
        assert_eq!(one.button, "Repair");
        let three = alert_for(
            Tool::Repair,
            "",
            Known {
                missing: 3,
                ..known()
            },
        )
        .1;
        assert_eq!(three.title, "3 apps that come with Sterenn OS were removed");
    }

    #[test]
    fn devices_wait_behind_a_paused_or_unread_system() {
        let devices = |system, devices| {
            alert_for(
                Tool::Update,
                "Its tile",
                Known {
                    system,
                    devices,
                    ..known()
                },
            )
            .1
            .title
        };
        assert_eq!(devices(system(false), Some(1)), "One device has an update.");
        assert_eq!(devices(system(false), Some(4)), "4 devices have an update.");
        assert_eq!(devices(system(true), Some(4)), "Updates are paused");
        assert_eq!(devices(None, Some(4)), "Its tile");
    }

    #[test]
    fn a_warning_without_words_says_its_tiles_caption() {
        let (rank, alert) = alert_for(Tool::Space, "Almost full last time", known());
        assert_eq!(alert.title, "Almost full last time");
        assert_eq!(alert.caption, Tool::Space.title());
        assert_eq!(rank, alert_for(Tool::Repair, "", known()).0);
    }

    #[test]
    fn every_button_can_be_kept_for_the_next_window() {
        let alerts = [
            alert_for(
                Tool::Space,
                "",
                Known {
                    own: own(Tool::Space),
                    ..known()
                },
            ),
            alert_for(Tool::Nvidia, "", known()),
            alert_for(Tool::Disks, "", known()),
            alert_for(
                Tool::Repair,
                "",
                Known {
                    missing: 2,
                    ..known()
                },
            ),
            alert_for(Tool::Update, "Its tile", known()),
        ];
        for (_, alert) in alerts {
            assert!(
                overview::ALERT_BUTTONS.contains(&alert.button),
                "{}",
                alert.button
            );
        }
    }
}
