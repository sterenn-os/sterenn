// The versions of the system on the disk, for the Update tool
// (updates_page.rs) and Update's row on The essentials (overview.rs): what
// `rpm-ostree status --json` lists (readable without root), the channel each
// version follows, the note the last rollback left
// (/var/lib/sterenn/update-hold), the new version the last check found
// (/run/sterenn/update-found.json, written by sterenn-bootc), and the older
// stable versions the registry offers (stable-YYYYMMDD tags).
//
// From the command line:
//   sterenn-tools --status   what the page would show, as text (tests)
//   sterenn-tools --older    the older stable versions it would list

use sterenn_apps::host;

/// The version left behind by the last rollback: "<digest> <version>", and
/// "by-itself" when this computer went back from it (sterenn-start-watch)
const HOLD: &str = "/var/lib/sterenn/update-hold";
/// The versions this computer went back from by itself, until they leave
/// the disk: "<digest> <version>" a line (sterenn-start-watch). HOLD is
/// removed as soon as a newer version is found
const NEVER_SHOWN: &str = "/var/lib/sterenn/starts/never-shown";
/// The new version the last check found, not downloaded yet
const FOUND: &str = "/run/sterenn/update-found.json";
const VENDOR: &str = "ghcr.io/sterenn-os/";

/// --older and --status: Some(exit code) when one of them is given
pub fn command_line(args: &[String]) -> Option<i32> {
    let older = args.iter().any(|arg| arg == "--older");
    if !older && !args.iter().any(|arg| arg == "--status") {
        return None;
    }
    let status = match read_status() {
        Ok(status) => status,
        Err(error) => {
            eprintln!("{error}");
            return Some(1);
        }
    };
    if older {
        for tag in stable_tags(status.booted.image()).unwrap_or_default() {
            println!("{tag}");
        }
    } else {
        println!("{}", status.summary());
    }
    Some(0)
}

/// One deployment (a version of the system on the disk), as rpm-ostree
/// lists them
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Deployment {
    pub version: String,
    /// "ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn:stable"
    reference: String,
    /// "sha256:..." (empty when rpm-ostree does not give it)
    digest: String,
    booted: bool,
    staged: bool,
}

pub use sterenn_apps::versions::{is_before, shown_version};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Channel {
    Stable,
    Testing,
    Dev,
    /// A date or version tag: no automatic updates
    Pinned,
}

impl Deployment {
    /// Its version as Sterenn OS shows it (F45.20261130.1)
    pub fn shown_version(&self) -> String {
        shown_version(&self.version)
    }

    /// The image name with its tag
    pub fn image(&self) -> &str {
        let image = self
            .reference
            .rsplit_once("docker://")
            .map_or(self.reference.as_str(), |(_, image)| image);
        image
            .strip_prefix("ostree-unverified-registry:")
            .unwrap_or(image)
    }

    /// The image tag ("stable", "stable-20261119"...)
    pub fn tag(&self) -> Option<&str> {
        self.image().rsplit_once(':').map(|(_, tag)| tag)
    }

    pub fn channel(&self) -> Option<Channel> {
        let image = self.image();
        if !image.starts_with(VENDOR) || image.contains('@') {
            return None;
        }
        let (_, tag) = image.rsplit_once(':')?;
        Some(match tag {
            "stable" => Channel::Stable,
            "testing" | "latest" => Channel::Testing,
            "dev" => Channel::Dev,
            _ => Channel::Pinned,
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub booted: Deployment,
    /// Downloaded update, which starts at the next restart
    pub staged: Option<Deployment>,
    /// The other version on the disk, one rollback away
    pub previous: Option<Deployment>,
    /// True when the previous version starts at the next restart: after a
    /// rollback, or when the version running was chosen in the boot menu
    pub rollback_queued: bool,
    /// The version running was chosen in the boot menu: the previous one
    /// is still the one that starts. The rollback leaves the version it
    /// went back from in the hold note, which tells the two apart.
    pub started_by_hand: bool,
    /// Version left behind by the last rollback
    pub held: Option<String>,
    /// It never reached the login screen: this computer went back by itself
    pub held_by_itself: bool,
    /// What the last check found (see new_version)
    pub found: Option<Found>,
    /// Whether updates go through (updates_checked.rs)
    pub health: crate::updates_checked::Health,
    /// A connection with a data limit: the automatic updates wait
    pub metered: bool,
}

/// A new version in the registry, found by the last check
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub version: String,
    digest: String,
}

impl Found {
    /// Its version as Sterenn OS shows it (F45.20261130.1)
    pub fn shown_version(&self) -> String {
        shown_version(&self.version)
    }

    /// The same image as this deployment (by its version when a digest is
    /// missing)
    fn is(&self, deployment: &Deployment) -> bool {
        if self.digest.is_empty() || deployment.digest.is_empty() {
            self.version == deployment.version
        } else {
            self.digest == deployment.digest
        }
    }
}

impl Status {
    /// The version the last check found, unless it is already on the disk
    /// (running, or downloaded since by the automatic update)
    pub fn new_version(&self) -> Option<&Found> {
        let found = self.found.as_ref()?;
        let on_disk = found.is(&self.booted) || self.staged.as_ref().is_some_and(|d| found.is(d));
        (!on_disk && !self.rollback_queued).then_some(found)
    }

    /// The version that "Go back to it" offers: not the one this computer
    /// went back from by itself, which would not show its login screen
    pub fn back_to(&self) -> Option<&Deployment> {
        self.previous.as_ref().filter(|previous| {
            !(self.held_by_itself && self.held.as_ref() == Some(&previous.version))
        })
    }

    /// Sets the previous version aside when it is one of NEVER_SHOWN
    fn leave_out(&mut self, never_shown: &str) {
        let Some(previous) = &self.previous else {
            return;
        };
        let left = never_shown.lines().any(|line| {
            let (digest, version) = line.split_once(' ').unwrap_or((line, ""));
            if previous.digest.is_empty() {
                version == previous.version
            } else {
                digest == previous.digest
            }
        });
        if left && !self.rollback_queued {
            self.held = Some(previous.version.clone());
            self.held_by_itself = true;
        }
    }

    /// The version that did not show its login screen here, until a newer
    /// one is found: this computer went back from it by itself
    pub fn went_back_from(&self) -> Option<&str> {
        let held = self.held.as_deref().filter(|_| self.held_by_itself)?;
        (held != self.booted.version
            && self.staged.is_none()
            && self.new_version().is_none()
            && !self.rollback_queued)
            .then_some(held)
    }

    /// The channel the next restart follows (switching channel stages the
    /// image of the new one)
    pub fn channel(&self) -> Option<Channel> {
        self.staged.as_ref().unwrap_or(&self.booted).channel()
    }

    fn summary(&self) -> String {
        let version = |d: Option<&Deployment>| d.map_or("none".to_owned(), |d| d.version.clone());
        format!(
            "current: {}\nchannel: {}\nstaged: {}\nprevious: {}\nrollback-queued: {}\n\
             started-by-hand: {}\nheld: {}",
            self.booted.version,
            match self.channel() {
                Some(Channel::Stable) => "stable",
                Some(Channel::Testing) => "testing",
                Some(Channel::Dev) => "dev",
                Some(Channel::Pinned) => "pinned",
                None => "unknown",
            },
            version(self.staged.as_ref()),
            version(self.previous.as_ref()),
            if self.rollback_queued { "yes" } else { "no" },
            if self.started_by_hand { "yes" } else { "no" },
            self.held.as_deref().unwrap_or("none"),
        )
    }
}

/// What Update's row tells about the system (overview.rs),
/// made by the page (updates_page.rs)
#[derive(Clone, Debug)]
pub struct Summary {
    pub version: String,
    /// The downloaded update, which starts at the next restart
    pub staged: Option<String>,
    /// On a version of its own, without updates
    pub paused: bool,
    /// The version that did not start here (Status::went_back_from)
    pub went_back_from: Option<String>,
    pub health: crate::updates_checked::Health,
}

/// The deployments from `rpm-ostree status --json` (readable without root),
/// or from the file named by STERENN_UPDATES_STATUS_JSON (previews)
pub fn read_status() -> Result<Status, String> {
    let json = match std::env::var_os("STERENN_UPDATES_STATUS_JSON") {
        Some(path) => std::fs::read_to_string(path).map_err(|error| error.to_string())?,
        None => {
            let output = std::process::Command::new("rpm-ostree")
                .args(["status", "--json"])
                .output()
                .map_err(|error| format!("rpm-ostree: {error}"))?;
            if !output.status.success() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            }
            String::from_utf8_lossy(&output.stdout).into_owned()
        }
    };
    let mut status = parse_status(
        &json,
        std::fs::read_to_string(host::file(HOLD)).ok().as_deref(),
    )?;
    status.leave_out(&std::fs::read_to_string(host::file(NEVER_SHOWN)).unwrap_or_default());
    status.health = crate::updates_checked::health();
    status.metered = crate::network::metered();
    let found = std::env::var_os("STERENN_UPDATES_FOUND_JSON")
        .map_or_else(|| host::file(FOUND), std::path::PathBuf::from);
    status.found = std::fs::read_to_string(found)
        .ok()
        .and_then(|json| parse_found(&json));
    // Not while a newer version is found or waits: that one gets fixes (a
    // version kept on purpose says so itself: "Updates are paused")
    if matches!(
        status.booted.channel(),
        Some(Channel::Stable | Channel::Testing | Channel::Dev)
    ) && status.staged.is_none()
        && status.new_version().is_none()
    {
        status.health = crate::updates_checked::ended(status.health, &status.booted.version);
    }
    Ok(status)
}

/// sterenn-bootc's note: {"version": "45.20261208", "digest": "sha256:..."}
pub fn parse_found(json: &str) -> Option<Found> {
    let value: serde_json::Value = serde_json::from_str(json).ok()?;
    let field = |key: &str| value[key].as_str().unwrap_or_default().to_owned();
    let digest = field("digest");
    let mut version = field("version");
    // An image without a version label: its digest, shortened
    if version.is_empty() {
        version = digest.chars().take(19).collect();
    }
    (!version.is_empty()).then_some(Found { version, digest })
}

/// The status from rpm-ostree's JSON and from the note the last rollback
/// left ("<digest of the version left behind> <its version>")
pub fn parse_status(json: &str, hold: Option<&str>) -> Result<Status, String> {
    let value: serde_json::Value = serde_json::from_str(json).map_err(|error| error.to_string())?;
    let deployments: Vec<Deployment> = value["deployments"]
        .as_array()
        .ok_or("rpm-ostree lists no deployments")?
        .iter()
        .map(|d| Deployment {
            version: d["version"].as_str().unwrap_or("?").to_owned(),
            reference: d["container-image-reference"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            digest: d["container-image-reference-digest"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            booted: d["booted"].as_bool().unwrap_or(false),
            staged: d["staged"].as_bool().unwrap_or(false),
        })
        .collect();
    let booted = deployments
        .iter()
        .find(|d| d.booted)
        .cloned()
        .ok_or("no booted deployment")?;
    // The first deployment is the one the next restart starts
    let rollback_queued = deployments.first().is_some_and(|d| !d.booted && !d.staged);
    let mut hold = hold.unwrap_or_default().split_whitespace().skip(1);
    let held = hold.next().map(str::to_owned);
    let running = held.as_deref() == Some(booted.version.as_str());
    let started_by_hand = rollback_queued && !running;
    let by_itself = hold.next() == Some("by-itself");
    // The one running, which stays: nothing is set aside (sterenn-bootc
    // removes the note at its next check). Nor an earlier one, left to use a
    // newer one again: no update brings it back
    let held = held.filter(|held| {
        rollback_queued || !(running || (!by_itself && is_before(held, &booted.version)))
    });
    Ok(Status {
        staged: deployments.iter().find(|d| d.staged).cloned(),
        previous: deployments.iter().find(|d| !d.booted && !d.staged).cloned(),
        booted,
        rollback_queued,
        started_by_hand,
        held,
        held_by_itself: by_itself,
        health: Default::default(),
        metered: false,
        found: None,
    })
}

/// Older stable versions of the image (newest first, at most 8): its
/// stable-YYYYMMDD tags, listed anonymously from the registry. The newest
/// is the current stable, which the "Get new features early" switch covers.
/// The error: what the registry (or curl) said, when the list could not be
/// read. An image that is not from the registry has no older versions.
/// The registry gives 1,000 tags at a time, whatever is asked.
pub fn stable_tags(image: &str) -> Result<Vec<String>, String> {
    let Some(path) = image
        .strip_prefix("ghcr.io/")
        .and_then(|rest| rest.rsplit_once(':'))
        .map(|(path, _)| path.to_owned())
    else {
        return Ok(Vec::new());
    };
    // An answer, and its Link header
    let curl = |args: &[&str]| -> Result<(serde_json::Value, String), String> {
        let output = std::process::Command::new("curl")
            .args(["-fsSL", "--max-time", "20", "-w", "\\n%header{link}"])
            .args(args)
            .output()
            .map_err(|error| format!("curl: {error}"))?;
        if !output.status.success() {
            let error = format!(
                "{}\ncurl: {}",
                String::from_utf8_lossy(&output.stderr).trim(),
                output.status
            );
            eprintln!("{error}");
            return Err(error);
        }
        let answer = String::from_utf8_lossy(&output.stdout);
        let (body, link) = answer.rsplit_once('\n').unwrap_or((&answer, ""));
        let body = serde_json::from_str(body).map_err(|error| format!("ghcr.io: {error}"))?;
        Ok((body, link.to_owned()))
    };
    let (token, _) = curl(&[&format!(
        "https://ghcr.io/token?scope=repository:{path}:pull"
    )])?;
    let token = token["token"]
        .as_str()
        .ok_or("ghcr.io: no token in the answer")?;
    let mut tags: Vec<String> = Vec::new();
    let mut next = Some(format!("/v2/{path}/tags/list?n=1000"));
    for _ in 0..TAG_PAGES {
        let Some(page) = next else { break };
        let (list, link) = curl(&[
            "-H",
            &format!("Authorization: Bearer {token}"),
            &format!("https://ghcr.io{page}"),
        ])?;
        let list = list["tags"].as_array().into_iter().flatten();
        tags.extend(list.filter_map(|tag| tag.as_str().map(str::to_owned)));
        next = next_page(&link);
    }
    Ok(older_stable(tags.iter().map(String::as_str)))
}

/// A list that never ends is not followed for ever: years of tags
const TAG_PAGES: usize = 50;

/// The path of the page that follows, from the registry's Link header:
/// `</v2/.../tags/list?last=...&n=...>; rel="next"`
fn next_page(link: &str) -> Option<String> {
    let (page, kind) = link.trim().strip_prefix('<')?.split_once('>')?;
    let page = page.strip_prefix("https://ghcr.io").unwrap_or(page);
    (page.starts_with("/v2/") && kind.contains("rel=\"next\"")).then(|| page.to_owned())
}

/// The stable-YYYYMMDD tags among an image's, newest first, without the
/// newest (the current stable) and at most 8
fn older_stable<'a>(tags: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut tags: Vec<String> = tags
        .filter(|tag| is_stable_tag(tag))
        .map(str::to_owned)
        .collect();
    tags.sort_unstable_by(|a, b| b.cmp(a));
    tags.dedup();
    tags.into_iter().skip(1).take(8).collect()
}

fn is_stable_tag(tag: &str) -> bool {
    tag.strip_prefix("stable-")
        .is_some_and(|date| date.len() == 8 && date.bytes().all(|b| b.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Said until something newer is found, waits or runs
    #[test]
    fn a_version_that_did_not_start_is_said_until_the_next_one() {
        let version = |version: &str| Deployment {
            version: version.to_owned(),
            ..Deployment::default()
        };
        let status = Status {
            booted: version("45.20261217"),
            held: Some("45.20261224".to_owned()),
            held_by_itself: true,
            ..Status::default()
        };
        assert_eq!(status.went_back_from(), Some("45.20261224"));
        for later in [
            Status {
                held_by_itself: false,
                ..status.clone()
            },
            Status {
                booted: version("45.20261224"),
                ..status.clone()
            },
            Status {
                staged: Some(version("45.20261231")),
                ..status.clone()
            },
            Status {
                found: parse_found(r#"{"version": "45.20261231"}"#),
                ..status.clone()
            },
        ] {
            assert_eq!(later.went_back_from(), None, "{later:?}");
        }
    }

    #[test]
    fn the_next_page_of_tags_is_on_the_registry() {
        let page = "/v2/sterenn-os/sterenn/tags/list?last=dev&n=1000";
        assert_eq!(
            next_page(&format!("<{page}>; rel=\"next\"\r\n")).as_deref(),
            Some(page)
        );
        assert_eq!(
            next_page(&format!("<https://ghcr.io{page}>; rel=\"next\"")).as_deref(),
            Some(page)
        );
        for link in [
            "",
            "<https://example.org/v2/tags>; rel=\"next\"",
            "<https://ghcr.io.example.org/v2/tags>; rel=\"next\"",
            "</v2/tags>; rel=\"prev\"",
            "/v2/tags",
        ] {
            assert_eq!(next_page(link), None, "{link}");
        }
    }

    const IMAGE: &str = "ostree-image-signed:docker://ghcr.io/sterenn-os/sterenn";

    /// rpm-ostree status --json, with only what the page reads: (version,
    /// image reference, booted, staged) in the order of the next restarts
    fn json(deployments: &[(&str, &str, bool, bool)]) -> String {
        let deployments: Vec<serde_json::Value> = deployments
            .iter()
            .map(|(version, reference, booted, staged)| {
                serde_json::json!({
                    "version": version,
                    "container-image-reference": reference,
                    "booted": booted,
                    "staged": staged,
                })
            })
            .collect();
        serde_json::json!({ "deployments": deployments }).to_string()
    }

    fn deployment(reference: &str) -> Deployment {
        Deployment {
            reference: reference.to_owned(),
            ..Deployment::default()
        }
    }

    #[test]
    fn reads_the_versions_on_the_disk() {
        let stable = format!("{IMAGE}:stable");
        // Up to date, with the version before it to go back to
        let status = parse_status(
            &json(&[
                ("45.20261128.1", &stable, true, false),
                ("45.20261126", &stable, false, false),
            ]),
            None,
        )
        .unwrap();
        assert_eq!(status.booted.version, "45.20261128.1");
        assert_eq!(status.staged, None);
        assert_eq!(status.previous.as_ref().unwrap().version, "45.20261126");
        assert!(!status.rollback_queued);
        assert_eq!(status.held, None);

        // An update is downloaded: it starts at the next restart, and the
        // version to go back to is still the one before
        let status = parse_status(
            &json(&[
                ("45.20261130", &stable, false, true),
                ("45.20261128.1", &stable, true, false),
                ("45.20261126", &stable, false, false),
            ]),
            None,
        )
        .unwrap();
        assert_eq!(status.staged.as_ref().unwrap().version, "45.20261130");
        assert_eq!(status.previous.as_ref().unwrap().version, "45.20261126");
        assert!(!status.rollback_queued);

        // After "Go back to it": the previous version is first, and the
        // helper noted the version left behind
        let status = parse_status(
            &json(&[
                ("45.20261126", &stable, false, false),
                ("45.20261128.1", &stable, true, false),
            ]),
            Some("sha256:1234 45.20261128.1\n"),
        )
        .unwrap();
        assert!(status.rollback_queued);
        assert!(!status.started_by_hand);
        assert_eq!(status.held.as_deref(), Some("45.20261128.1"));
        assert!(!status.held_by_itself);

        // This computer went back by itself, and restarted
        let status = parse_status(
            &json(&[
                ("45.20261126", &stable, true, false),
                ("45.20261128.1", &stable, false, false),
            ]),
            Some("sha256:1234 45.20261128.1 by-itself\n"),
        )
        .unwrap();
        assert_eq!(status.held.as_deref(), Some("45.20261128.1"));
        assert!(status.held_by_itself);
        // ... from a version that is not one to go back to, unless the
        // person left it
        assert_eq!(status.back_to(), None);
        let left = Status {
            held_by_itself: false,
            ..status.clone()
        };
        assert_eq!(left.back_to(), status.previous.as_ref());
        let older = Status {
            held: Some("45.20261120".to_owned()),
            ..status.clone()
        };
        assert_eq!(older.back_to(), status.previous.as_ref());

        // The version before chosen in the boot menu: the newer one still
        // starts at the next restart, and nothing was set aside (or an
        // older version was)
        for hold in [None, Some("sha256:1234 45.20261120\n")] {
            let status = parse_status(
                &json(&[
                    ("45.20261128.1", &stable, false, false),
                    ("45.20261126", &stable, true, false),
                ]),
                hold,
            )
            .unwrap();
            assert!(status.rollback_queued);
            assert!(status.started_by_hand);
            assert_eq!(status.booted.version, "45.20261126");
            assert_eq!(status.previous.as_ref().unwrap().version, "45.20261128.1");
        }

        // Left by itself, then a newer one was found, which removed the
        // note: still not one to go back to while it is on the disk
        let versions = json(&[
            ("45.20261126", &stable, true, false),
            ("45.20261128.1", &stable, false, false),
        ]);
        let mut status = parse_status(&versions, None).unwrap();
        status.leave_out("sha256:9 45.20261120\n");
        assert_eq!(status.back_to(), status.previous.as_ref());
        status.leave_out("sha256:9 45.20261120\nsha256:1234 45.20261128.1\n");
        assert_eq!(status.back_to(), None);
        assert_eq!(status.held.as_deref(), Some("45.20261128.1"));
        // (by its digest when rpm-ostree gives it)
        let mut status = parse_status(&versions, None).unwrap();
        status.previous.as_mut().unwrap().digest = "sha256:5678".to_owned();
        status.leave_out("sha256:1234 45.20261128.1\n");
        assert!(status.back_to().is_some() && status.held.is_none());

        // The one set aside runs, chosen in the boot menu and kept, or the
        // return to the other one failed: nothing is set aside
        let status = parse_status(
            &json(&[
                ("45.20261128.1", &stable, true, false),
                ("45.20261126", &stable, false, false),
            ]),
            Some("sha256:1234 45.20261128.1 by-itself\n"),
        )
        .unwrap();
        assert_eq!(status.held, None);
        assert_eq!(status.back_to(), status.previous.as_ref());

        // The newer one used again: the earlier one left for it is one to go
        // back to, not one set aside. Unless it never showed its login screen
        // (an earlier version comes by a recall)
        let again = json(&[
            ("45.20261128.1", &stable, true, false),
            ("45.20261126", &stable, false, false),
        ]);
        let status = parse_status(&again, Some("sha256:1234 45.20261126\n")).unwrap();
        assert_eq!(status.held, None);
        assert_eq!(status.back_to(), status.previous.as_ref());
        let status = parse_status(&again, Some("sha256:1234 45.20261126 by-itself\n")).unwrap();
        assert_eq!(status.held.as_deref(), Some("45.20261126"));
        assert_eq!(status.back_to(), None);

        // A first installation: nothing to go back to
        let status = parse_status(&json(&[("45.20261128.1", &stable, true, false)]), None).unwrap();
        assert_eq!(status.previous, None);
        assert!(!status.rollback_queued);
        assert!(!status.started_by_hand);
    }

    /// The version a check found shows until it is on the disk, never
    /// while going back to the previous version
    #[test]
    fn says_the_new_version_found() {
        let stable = format!("{IMAGE}:stable");
        let with_digests = |deployments: &[(&str, bool, bool, &str)]| {
            let deployments: Vec<serde_json::Value> = deployments
                .iter()
                .map(|(version, booted, staged, digest)| {
                    serde_json::json!({
                        "version": version,
                        "container-image-reference": stable,
                        "container-image-reference-digest": digest,
                        "booted": booted,
                        "staged": staged,
                    })
                })
                .collect();
            serde_json::json!({ "deployments": deployments }).to_string()
        };
        let found = parse_found(r#"{"version":"45.20261208","digest":"sha256:new"}"#);
        assert_eq!(found.as_ref().unwrap().shown_version(), "F45.20261208");

        let mut status = parse_status(
            &with_digests(&[("45.20261203.2", true, false, "sha256:old")]),
            None,
        )
        .unwrap();
        status.found = found.clone();
        assert_eq!(status.new_version(), found.as_ref());

        // Downloaded since: the version waiting for a restart says it
        let mut status = parse_status(
            &with_digests(&[
                ("45.20261208", false, true, "sha256:new"),
                ("45.20261203.2", true, false, "sha256:old"),
            ]),
            None,
        )
        .unwrap();
        status.found = found.clone();
        assert_eq!(status.new_version(), None);

        // Without digests (an older rpm-ostree), by the version
        let mut status =
            parse_status(&json(&[("45.20261208", &stable, true, false)]), None).unwrap();
        status.found = found.clone();
        assert_eq!(status.new_version(), None);

        // While going back to the previous version
        let mut status = parse_status(
            &with_digests(&[
                ("45.20261126", false, false, "sha256:before"),
                ("45.20261203.2", true, false, "sha256:old"),
            ]),
            Some("sha256:old 45.20261203.2\n"),
        )
        .unwrap();
        status.found = found;
        assert_eq!(status.new_version(), None);

        // A note that says nothing, and an image without a version label
        assert_eq!(parse_found("{}"), None);
        assert_eq!(parse_found("not JSON"), None);
        assert_eq!(
            parse_found(r#"{"version":"","digest":"sha256:0123456789abcdef"}"#)
                .unwrap()
                .version,
            "sha256:0123456789ab"
        );
    }

    /// What cannot be read is an error with its cause, which the page
    /// shows: never a made-up status
    #[test]
    fn refuses_a_status_it_does_not_understand() {
        assert!(parse_status("not JSON", None).is_err());
        assert_eq!(
            parse_status("{}", None).unwrap_err(),
            "rpm-ostree lists no deployments"
        );
        let stable = format!("{IMAGE}:stable");
        assert_eq!(
            parse_status(&json(&[("45.20261126", &stable, false, false)]), None).unwrap_err(),
            "no booted deployment"
        );
        // A note cut short holds no version
        let status = parse_status(
            &json(&[("45.20261128.1", &stable, true, false)]),
            Some("sha256:1234"),
        )
        .unwrap();
        assert_eq!(status.held, None);
    }

    #[test]
    fn tells_the_channel_from_the_image() {
        let channel = |reference: &str| deployment(reference).channel();
        assert_eq!(channel(&format!("{IMAGE}:stable")), Some(Channel::Stable));
        assert_eq!(channel(&format!("{IMAGE}:testing")), Some(Channel::Testing));
        // The testing channel's first name
        assert_eq!(channel(&format!("{IMAGE}:latest")), Some(Channel::Testing));
        assert_eq!(channel(&format!("{IMAGE}:dev")), Some(Channel::Dev));
        assert_eq!(
            channel(&format!("{IMAGE}-nvidia:stable")),
            Some(Channel::Stable)
        );
        // An older stable version, or a version by its number: no updates
        assert_eq!(
            channel(&format!("{IMAGE}:stable-20261119")),
            Some(Channel::Pinned)
        );
        assert_eq!(
            channel(&format!("{IMAGE}:45.20261128.1")),
            Some(Channel::Pinned)
        );
        // The other ways rpm-ostree and bootc write the image
        assert_eq!(
            channel("ostree-unverified-registry:ghcr.io/sterenn-os/sterenn:stable"),
            Some(Channel::Stable)
        );
        assert_eq!(
            channel("ostree-unverified-image:docker://ghcr.io/sterenn-os/sterenn:testing"),
            Some(Channel::Testing)
        );
        // Not ours, or pinned by digest: the page offers no channel
        assert_eq!(
            channel("ostree-image-signed:docker://ghcr.io/ublue-os/bluefin:stable"),
            None
        );
        assert_eq!(channel(&format!("{IMAGE}@sha256:1234")), None);
        assert_eq!(channel(&format!("{IMAGE}:stable@sha256:1234")), None);
        assert_eq!(channel(""), None);

        let tagged = deployment(&format!("{IMAGE}:stable-20261119"));
        assert_eq!(tagged.image(), "ghcr.io/sterenn-os/sterenn:stable-20261119");
        assert_eq!(tagged.tag(), Some("stable-20261119"));
    }

    /// The channel is the one of the next restart: switching channel
    /// downloads the image of the new one first
    #[test]
    fn follows_the_channel_of_the_downloaded_version() {
        let status = parse_status(
            &json(&[
                ("45.20261130", &format!("{IMAGE}:testing"), false, true),
                ("45.20261128.1", &format!("{IMAGE}:stable"), true, false),
            ]),
            None,
        )
        .unwrap();
        assert_eq!(status.channel(), Some(Channel::Testing));
        assert_eq!(
            status.summary(),
            "current: 45.20261128.1\nchannel: testing\nstaged: 45.20261130\n\
             previous: none\nrollback-queued: no\nstarted-by-hand: no\nheld: none"
        );
    }

    /// Versions are shown with F for Fedora. The summary (--status, for
    /// the tests) keeps rpm-ostree's numbers
    #[test]
    fn shows_the_versions_with_f_for_fedora() {
        assert_eq!(shown_version("45.20261130.1"), "F45.20261130.1");
        assert_eq!(shown_version("45.20261130"), "F45.20261130");
        assert_eq!(
            shown_version("45.20261130-dev.abc1234"),
            "F45.20261130-dev.abc1234"
        );
        assert_eq!(shown_version("F45.20261130"), "F45.20261130");
        assert_eq!(shown_version("?"), "?");
        assert_eq!(shown_version(""), "");
        let status = parse_status(
            &json(&[("45.20261128.1", &format!("{IMAGE}:stable"), true, false)]),
            None,
        )
        .unwrap();
        assert_eq!(status.booted.shown_version(), "F45.20261128.1");
        assert!(status.summary().starts_with("current: 45.20261128.1\n"));
    }

    #[test]
    fn lists_the_older_stable_versions() {
        assert!(is_stable_tag("stable-20261119"));
        for tag in [
            "stable",
            "stable-2026111",
            "stable-202611190",
            "stable-2026111a",
            "testing-20261119",
            "45.20261119",
            "sha256-1234.sig",
        ] {
            assert!(!is_stable_tag(tag), "{tag}");
        }
        // Newest first, without the current stable (the newest)
        let tags = [
            "stable-20261112",
            "testing",
            "stable",
            "stable-20261126",
            "45.20261119",
            "stable-20261119",
        ];
        assert_eq!(
            older_stable(tags.into_iter()),
            ["stable-20261119", "stable-20261112"]
        );
        // At most 8, the most recent ones
        let many: Vec<String> = (1..=12)
            .map(|day| format!("stable-202611{day:02}"))
            .collect();
        let older = older_stable(many.iter().map(String::as_str));
        assert_eq!(older.len(), 8);
        assert_eq!(older[0], "stable-20261111");
        assert_eq!(older[7], "stable-20261104");
        assert!(older_stable(["stable-20261126"].into_iter()).is_empty());
        // (a page of the registry given twice)
        let twice = ["stable-20261126", "stable-20261119"].repeat(2);
        assert_eq!(older_stable(twice.into_iter()), ["stable-20261119"]);
        assert!(older_stable(std::iter::empty()).is_empty());
    }
}
