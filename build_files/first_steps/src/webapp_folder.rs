// Web apps (webapps.rs): their folder in the app list. COSMIC's App Library
// reads its folders from ~/.config/cosmic/com.system76.CosmicAppLibrary/
// v1/groups, else from the system's copy in /usr/share/cosmic (Sterenn OS
// ships one); a "Web apps" folder shows the launchers of the category
// X-Sterenn-WebApp while there are web apps. Its name has its own
// translations, short enough for the folder's button: the App Library
// shows one line of 96 px there ("Applications web" read "Applications").
//
// The file is read and written with the App Library's own types
// (cosmic-applibrary's app_group.rs, AppGroup and FilterType), so that a
// change of its format in a new COSMIC shows: the file is then left as it
// is, and the unit tests fail on the system's copy.

use crate::i18n::tr;
use crate::webapp_launcher::{CATEGORY, installed};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// The app list's folders: this account's, or the system's
pub const GROUPS: &str = "cosmic/com.system76.CosmicAppLibrary/v1/groups";

/// The folder's name (i18n::tr leaves the context out)
const NAME: &str = "App Library folder|Web apps";

pub const TEXTS: &[&str] = &[NAME];

/// A folder of the app list (cosmic-applibrary's AppGroup)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct AppGroup {
    pub name: String,
    pub icon: String,
    pub filter: FilterType,
}

/// What a folder shows (cosmic-applibrary's FilterType)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub enum FilterType {
    AppIds(Vec<String>),
    Categories {
        categories: Vec<String>,
        exclude: Vec<String>,
        include: Vec<String>,
    },
    None,
}

/// The folders of a groups file; None when it is not one
pub fn groups(text: &str) -> Option<Vec<AppGroup>> {
    ron::from_str(text).ok()
}

/// Adds the app list's "Web apps" folder while there are web apps, and
/// takes it away with the last one (this account's folders then are the
/// system's again, unless the person changed them). True when the folders
/// changed: the App Library reads them only when it starts, see
/// restart_app_library.
pub fn update_folder() -> bool {
    let mine = crate::system::xdg("XDG_CONFIG_HOME", ".config").join(GROUPS);
    let system = std::fs::read_to_string(Path::new("/usr/share").join(GROUPS)).ok();
    let Some(current) = std::fs::read_to_string(&mine)
        .ok()
        .or_else(|| system.clone())
    else {
        return false;
    };
    let Some(updated) = with_folder(&current, !installed().is_empty(), tr(NAME)) else {
        return false;
    };
    if updated == current {
        return false;
    }
    let same_as_system = system
        .as_deref()
        .and_then(groups)
        .zip(groups(&updated))
        .is_some_and(|(system, updated)| system == updated);
    if same_as_system {
        return std::fs::remove_file(&mine).is_ok();
    }
    if let Some(dir) = mine.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(&mine, updated).is_ok()
}

/// The App Library reads its folders only when it starts, and the session
/// starts it again at once when it ends: it is ended (this person's own,
/// hidden at that moment) so that a new or removed folder shows.
pub fn restart_app_library() {
    use std::os::unix::fs::MetadataExt;
    let Ok(uid) = std::fs::metadata("/proc/self").map(|meta| meta.uid()) else {
        return;
    };
    // (a process name is cut to 15 characters)
    let _ = std::process::Command::new("pkill")
        .args(["--uid", &uid.to_string(), "--exact", "cosmic-app-libr"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Whether a folder is the web apps' one
fn is_web_apps(group: &AppGroup) -> bool {
    matches!(&group.filter, FilterType::Categories { categories, .. }
        if categories.iter().any(|category| category == CATEGORY))
}

/// The names Sterenn OS gives the folder, in every language: its own, and
/// before, the web apps tool's ("Applications web")
fn given_name(name: &str) -> bool {
    crate::i18n::without_context(NAME) == name
        || name == "Web apps"
        || crate::i18n::TOOLS.languages.iter().any(|(_, po)| {
            crate::i18n::parse_po(po)
                .iter()
                .any(|(id, text)| (id == NAME || id == "Web apps") && text == name)
        })
}

/// The folders (a groups file) with the web apps' folder or without it,
/// unchanged when it already is as wanted; None when they cannot be read.
/// A name Sterenn OS gave the folder (another language, an older version)
/// becomes this one; a name the person chose stays.
pub fn with_folder(text: &str, wanted: bool, name: &str) -> Option<String> {
    let mut folders = groups(text)?;
    let present = folders.iter().any(is_web_apps);
    let mut renamed = false;
    for folder in folders.iter_mut().filter(|folder| is_web_apps(folder)) {
        if wanted && folder.name != name && given_name(&folder.name) {
            folder.name = name.to_owned();
            renamed = true;
        }
    }
    if wanted == present && !renamed {
        return Some(text.to_owned());
    }
    if wanted && !present {
        folders.push(AppGroup {
            name: name.to_owned(),
            icon: "folder-symbolic".to_owned(),
            filter: FilterType::Categories {
                categories: vec![CATEGORY.to_owned()],
                exclude: Vec::new(),
                include: Vec::new(),
            },
        });
    } else if !wanted {
        folders.retain(|group| !is_web_apps(group));
    }
    ron::ser::to_string_pretty(&folders, ron::ser::PrettyConfig::new())
        .ok()
        .map(|text| text + "\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system's folders (system_files) read with the App Library's
    /// types: a COSMIC that changes their format fails here
    fn system_groups() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../system_files/usr/share")
            .join(GROUPS);
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    #[test]
    fn reads_the_system_folders() {
        let folders = groups(&system_groups()).expect("the system's groups file");
        assert!(folders.len() > 3);
        assert!(!folders.iter().any(is_web_apps));
    }

    #[test]
    fn adds_and_removes_the_folder() {
        let system = system_groups();
        let with = with_folder(&system, true, "Applis web").unwrap();
        assert!(with.contains("name: \"Applis web\""), "{with}");
        assert!(with.contains("\"X-Sterenn-WebApp\""), "{with}");
        let (before, after) = (groups(&system).unwrap(), groups(&with).unwrap());
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(after[..before.len()], before[..]);
        assert_eq!(with_folder(&with, true, "Applis web").unwrap(), with);
        let without = with_folder(&with, false, "Web apps").unwrap();
        assert_eq!(groups(&without).unwrap(), before);
        assert_eq!(with_folder(&system, false, "Web apps").unwrap(), system);
        assert_eq!(with_folder("not a list", true, "Web apps"), None);
        // A folder with a field this version does not know is left alone
        let newer = "[(name: \"A\", icon: \"a\", filter: None, popup: true)]";
        assert_eq!(with_folder(newer, true, "Web apps"), None);
        // Names with quotes stay one name
        let quoted = with_folder("[]", true, "Web \"apps\"").unwrap();
        assert_eq!(groups(&quoted).unwrap()[0].name, "Web \"apps\"");
    }

    /// A name Sterenn OS gave the folder takes the new one (the French
    /// "Applications web" of the older versions, another language); the
    /// person's own name stays
    #[test]
    fn renames_the_folder_it_named() {
        let system = system_groups();
        let older = with_folder(&system, true, "Applications web").unwrap();
        let renamed = with_folder(&older, true, "Applis web").unwrap();
        let folders = groups(&renamed).unwrap();
        assert_eq!(
            folders.iter().filter(|folder| is_web_apps(folder)).count(),
            1
        );
        assert_eq!(folders.last().unwrap().name, "Applis web");
        assert_eq!(with_folder(&renamed, true, "Applis web").unwrap(), renamed);
        let english = with_folder(&renamed, true, "Web apps").unwrap();
        assert_eq!(groups(&english).unwrap().last().unwrap().name, "Web apps");
        let own = with_folder(&system, true, "Mes sites").unwrap();
        assert_eq!(with_folder(&own, true, "Applis web").unwrap(), own);
    }

    /// The folder's name fits on the one line of its button in every
    /// language: 128 px, less 16 px on each side (cosmic-applibrary)
    #[test]
    fn the_name_fits_its_button() {
        for (lang, catalog) in crate::text_width::catalogs("po/tools") {
            let name = crate::text_width::in_catalog(&catalog, NAME);
            assert!(
                crate::text_width::width(name, 14.0) <= 96.0,
                "{lang}: {name} is cut in the App Library"
            );
        }
    }
}
