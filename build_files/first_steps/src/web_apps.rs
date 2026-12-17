// The web apps of an account (Control Center's Web apps, webapp_launcher.rs):
// their launchers' ids, and the list of them, which the tiles of Install
// apps also show in the first steps tour.

use std::path::PathBuf;

/// What launchers of web apps start with
pub const ID_PREFIX: &str = "io.github.sterenn_os.WebApp_";

/// The launcher's key that keeps the web app's address
pub const URL_KEY: &str = "X-Sterenn-WebApp-Url";

/// A web app found on this account
#[derive(Clone, Debug, PartialEq)]
pub struct WebApp {
    pub id: String,
    pub name: String,
    pub url: String,
}

/// The folder of this account's launchers
pub fn applications() -> PathBuf {
    crate::system::xdg("XDG_DATA_HOME", ".local/share").join("applications")
}

/// A web app's id as Control Center makes them: what follows the prefix names
/// a folder (its profile, its icons), so only letters, digits and "_"
pub fn valid_id(id: &str) -> bool {
    id.strip_prefix(ID_PREFIX).is_some_and(|name| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// The web apps of this account, by name
pub fn installed() -> Vec<WebApp> {
    let Ok(entries) = std::fs::read_dir(applications()) else {
        return Vec::new();
    };
    let mut apps: Vec<WebApp> = entries
        .flatten()
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            let id = file.strip_suffix(".desktop")?;
            if !valid_id(id) {
                return None;
            }
            let content = std::fs::read_to_string(entry.path()).ok()?;
            let value = |key: &str| {
                content
                    .lines()
                    .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
                    .map(str::to_owned)
            };
            Some(WebApp {
                id: id.to_owned(),
                name: value("Name")?,
                url: value(URL_KEY)?,
            })
        })
        .collect();
    apps.sort_by_key(|app| crate::i18n::fold(&app.name));
    apps
}

/// The names of this account's web apps, in their order
pub fn names() -> Vec<String> {
    installed().into_iter().map(|app| app.name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_account_s_web_apps() {
        let host = crate::host::Host::new("web-apps");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        assert!(installed().is_empty());
        let launcher = |id: &str, content: &str| {
            host.write(
                &format!("/home/lea/.local/share/applications/{id}.desktop"),
                content,
            );
        };
        launcher(
            "io.github.sterenn_os.WebApp_Zoo",
            "[Desktop Entry]\nName=Zoo\nX-Sterenn-WebApp-Url=https://zoo.example.org\n",
        );
        launcher(
            "io.github.sterenn_os.WebApp_Eclair",
            "[Desktop Entry]\nName=Éclair\nX-Sterenn-WebApp-Url=https://eclair.example.org\n",
        );
        // Not a web app, a name that is no id, no address
        launcher(
            "org.example.App",
            "Name=App\nX-Sterenn-WebApp-Url=https://example.org\n",
        );
        launcher(
            "io.github.sterenn_os.WebApp_a.b",
            "Name=Dot\nX-Sterenn-WebApp-Url=x\n",
        );
        launcher("io.github.sterenn_os.WebApp_None", "Name=None\n");
        assert_eq!(names(), ["Éclair", "Zoo"]);
        assert_eq!(installed()[1].url, "https://zoo.example.org");
    }

    #[test]
    fn validates_ids() {
        assert!(valid_id("io.github.sterenn_os.WebApp_laposte_fr"));
        assert!(!valid_id("io.github.sterenn_os.WebApp_"));
        assert!(!valid_id("io.github.sterenn_os.WebApp_.."));
        assert!(!valid_id("io.github.sterenn_os.WebApp_a/b"));
        assert!(!valid_id("io.github.sterenn_os.WebApp_a b"));
        assert!(!valid_id("org.mozilla.firefox"));
    }
}
