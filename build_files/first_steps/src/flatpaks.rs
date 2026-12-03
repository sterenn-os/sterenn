// Installs and removes the apps of the lists (apps.rs) for everyone, as
// the tour and Sterenn OS Tools do. They come from Flathub, except an app
// whose publisher has its own Flatpak repository: that repository is added
// with the app and removed with it, so that nothing checks it for updates
// otherwise, and its filter lets only that app come from it.

use crate::apps::GEFORCE_NOW_APP;
use crate::failure::{self, Outcome};
use std::collections::BTreeSet;
use std::process::Stdio;

/// A publisher's own Flatpak repository
pub struct Repo {
    /// Its name among the system's Flatpak remotes
    pub name: &'static str,
    /// Its descriptor, downloaded when the image is built (50-services.sh)
    pub descriptor: &'static str,
    /// Only the app and its own extensions: its runtime comes from Flathub
    pub filter: &'static str,
}

/// NVIDIA's, for GeForce NOW: the name NVIDIA's instructions give it
pub const NVIDIA: Repo = Repo {
    name: "GeForceNOW",
    descriptor: "/usr/share/sterenn/flatpak/geforcenow.flatpakrepo",
    filter: "/usr/share/sterenn/flatpak/geforcenow.filter",
};

/// Where an app comes from when it is not Flathub
pub fn repo(app: &str) -> Option<&'static Repo> {
    (app == GEFORCE_NOW_APP).then_some(&NVIDIA)
}

/// Installs apps for everyone. None: a password prompt was dismissed; the
/// last failure otherwise.
pub async fn install(apps: Vec<String>) -> Outcome {
    run(install_steps(&apps)).await
}

/// Removes apps installed for everyone, and the repository of one that came
/// from its publisher's. None: a password prompt was dismissed; the last
/// failure otherwise.
pub async fn uninstall(apps: Vec<String>) -> Outcome {
    if apps.is_empty() {
        return Some(Ok(()));
    }
    let remotes = system_remotes().await;
    run(uninstall_steps(&apps, &remotes)).await
}

/// flatpak's arguments, step by step: the commands of a step stop at the
/// first that fails (no install from a repository that could not be added)
type Steps = Vec<Vec<Vec<String>>>;

fn args(fixed: &[&str], more: impl IntoIterator<Item = String>) -> Vec<String> {
    fixed
        .iter()
        .map(|arg| (*arg).to_owned())
        .chain(more)
        .collect()
}

/// Flathub's apps in one go, then each of the others after its repository
fn install_steps(apps: &[String]) -> Steps {
    let (theirs, flathub): (Vec<&String>, Vec<&String>) =
        apps.iter().partition(|app| repo(app).is_some());
    let mut steps = Vec::new();
    if !flathub.is_empty() {
        steps.push(vec![args(
            &["install", "--system", "--noninteractive", "-y", "flathub"],
            flathub.into_iter().cloned(),
        )]);
    }
    for app in theirs {
        let Some(repo) = repo(app) else { continue };
        let filter = format!("--filter={}", repo.filter);
        steps.push(vec![
            args(
                &["remote-add", "--system", "--if-not-exists", &filter],
                [repo.name.to_owned(), repo.descriptor.to_owned()],
            ),
            args(
                &["install", "--system", "--noninteractive", "-y", repo.name],
                [app.clone()],
            ),
        ]);
    }
    steps
}

/// The apps in one go, then the repositories of those that had one (the
/// ones the system has: `remotes`)
fn uninstall_steps(apps: &[String], remotes: &BTreeSet<String>) -> Steps {
    if apps.is_empty() {
        return Vec::new();
    }
    let mut step = vec![args(
        &["uninstall", "--system", "--noninteractive", "-y"],
        apps.iter().cloned(),
    )];
    let mut names: Vec<&str> = apps
        .iter()
        .filter_map(|app| repo(app))
        .map(|repo| repo.name)
        .collect();
    names.sort_unstable();
    names.dedup();
    for name in names.into_iter().filter(|name| remotes.contains(*name)) {
        step.push(args(&["remote-delete", "--system"], [name.to_owned()]));
    }
    vec![step]
}

async fn run(steps: Steps) -> Outcome {
    let mut result = Ok(());
    for step in steps {
        for args in step {
            match failure::run("flatpak", args, None).await {
                Some(Ok(())) => {}
                Some(Err(failure)) => {
                    result = Err(failure);
                    break;
                }
                None => return None,
            }
        }
    }
    Some(result)
}

/// The names of the system's Flatpak remotes
async fn system_remotes() -> BTreeSet<String> {
    tokio::process::Command::new("flatpak")
        .args(["remotes", "--system", "--columns=name"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await
        .map(|output| {
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(|line| line.trim().to_owned())
                .filter(|line| !line.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apps::CATEGORIES;

    fn owned(apps: &[&str]) -> Vec<String> {
        apps.iter().map(|app| (*app).to_owned()).collect()
    }

    #[test]
    fn flathub_apps_install_in_one_go() {
        let steps = install_steps(&owned(&["org.gimp.GIMP", "org.kde.krita"]));
        assert_eq!(
            steps,
            vec![vec![owned(&[
                "install",
                "--system",
                "--noninteractive",
                "-y",
                "flathub",
                "org.gimp.GIMP",
                "org.kde.krita"
            ])]]
        );
        assert!(install_steps(&[]).is_empty());
    }

    #[test]
    fn geforce_now_comes_from_nvidia_after_its_repository() {
        let steps = install_steps(&owned(&[GEFORCE_NOW_APP, "com.valvesoftware.Steam"]));
        assert_eq!(steps.len(), 2);
        assert_eq!(steps[0][0].last().unwrap(), "com.valvesoftware.Steam");
        assert!(!steps[0][0].iter().any(|arg| arg == GEFORCE_NOW_APP));
        assert_eq!(
            steps[1],
            vec![
                owned(&[
                    "remote-add",
                    "--system",
                    "--if-not-exists",
                    "--filter=/usr/share/sterenn/flatpak/geforcenow.filter",
                    "GeForceNOW",
                    "/usr/share/sterenn/flatpak/geforcenow.flatpakrepo"
                ]),
                owned(&[
                    "install",
                    "--system",
                    "--noninteractive",
                    "-y",
                    "GeForceNOW",
                    GEFORCE_NOW_APP
                ]),
            ]
        );
    }

    #[test]
    fn removing_geforce_now_removes_its_repository() {
        let remotes: BTreeSet<String> = ["flathub", "GeForceNOW"].map(str::to_owned).into();
        let steps = uninstall_steps(&owned(&[GEFORCE_NOW_APP, "net.lutris.Lutris"]), &remotes);
        assert_eq!(steps.len(), 1);
        assert_eq!(
            steps[0][0][..4],
            owned(&["uninstall", "--system", "--noninteractive", "-y"])
        );
        assert_eq!(
            steps[0][1],
            owned(&["remote-delete", "--system", "GeForceNOW"])
        );
        // Already gone: nothing to remove
        let steps = uninstall_steps(&owned(&[GEFORCE_NOW_APP]), &BTreeSet::new());
        assert_eq!(steps[0].len(), 1);
        // A Flathub app alone: Flathub stays
        let steps = uninstall_steps(&owned(&["net.lutris.Lutris"]), &remotes);
        assert_eq!(steps[0].len(), 1);
    }

    #[test]
    fn geforce_now_is_in_the_games_list() {
        let games = &CATEGORIES[crate::apps::GAMES];
        assert!(
            games
                .tools()
                .any(|tool| { tool.kind == crate::devtools::ToolKind::Flatpak(GEFORCE_NOW_APP) })
        );
    }
}
