// Web apps (webapps.rs): their folder in the app list. COSMIC's App Library
// reads its folders from ~/.config/cosmic/com.system76.CosmicAppLibrary/
// v1/groups, else from the system's copy in /usr/share/cosmic (Sterenn OS
// ships one). A "Web apps" folder shows the launchers of the category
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

/// The app ids the system's folders named at the last update, one a line:
/// only the ones named since are brought into this account's own folders,
/// so that an app the person moved stays where they put it
const KNOWN_IDS: &str = "sterenn/app-library-ids";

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

/// The folders of a groups file. None when it is not one
pub fn groups(text: &str) -> Option<Vec<AppGroup>> {
    ron::from_str(text).ok()
}

/// Brings this account's own copy of the folders (written for the web apps,
/// or when the person changes them) up to date: it does not follow the
/// system's, so a new app of ours is added to it (with_new_apps). Adds the
/// app list's "Web apps" folder while there are web apps, and takes it away
/// with the last one (this account's folders then are the system's again,
/// unless the person changed them). True when the folders changed: the App
/// Library reads them only when it starts, see restart_app_library.
pub fn update_folder() -> bool {
    let mine = crate::system::xdg("XDG_CONFIG_HOME", ".config").join(GROUPS);
    let system = sterenn_apps::host::file("/usr/share").join(GROUPS);
    let system = std::fs::read_to_string(system).ok();
    let system_folders = system.as_deref().and_then(groups);
    let mut own = std::fs::read_to_string(&mine).ok();
    // (empty, as a full disk could leave it: the system's again)
    let emptied = own.as_ref().is_some_and(|text| text.trim().is_empty())
        && std::fs::remove_file(&mine).is_ok();
    if emptied {
        own = None;
    }
    let Some(current) = own.clone().or_else(|| system.clone()) else {
        return false;
    };
    let known_file = crate::system::xdg("XDG_STATE_HOME", ".local/state").join(KNOWN_IDS);
    let known_text = std::fs::read_to_string(&known_file).unwrap_or_default();
    let known: Vec<&str> = known_text.lines().collect();
    let caught_up = match (&own, &system_folders) {
        (Some(own), Some(system)) => with_new_apps(own, system, &known),
        _ => Some(current.clone()),
    };
    let Some(updated) =
        caught_up.and_then(|text| with_folder(&text, !installed().is_empty(), tr(NAME)))
    else {
        return false;
    };
    let changed = updated != current || emptied;
    if updated != current && !save(&mine, system_folders.as_deref(), &updated) {
        return false;
    }
    // (once this account's folders have them)
    if let Some(ids) = system_folders.as_deref().map(app_ids)
        && ids != known
    {
        if let Some(dir) = known_file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = crate::system::write_whole(&known_file, ids.join("\n") + "\n");
    }
    changed
}

/// Writes this account's folders, or removes its copy when they are the
/// system's
fn save(mine: &Path, system: Option<&[AppGroup]>, updated: &str) -> bool {
    let same_as_system = system
        .zip(groups(updated))
        .is_some_and(|(system, updated)| system == updated.as_slice());
    if same_as_system {
        return std::fs::remove_file(mine).is_ok();
    }
    if let Some(dir) = mine.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    crate::system::write_whole(mine, updated).is_ok()
}

/// This account's folders (a groups file) with the apps that the system's
/// folders name and `known` does not: each joins this account's folder that
/// is the system's one, and leaves COSMIC's folders as the system's copy
/// says. An app the person already put in a folder stays there only.
/// Unchanged when there is none. None when the folders cannot be read.
pub fn with_new_apps(text: &str, system: &[AppGroup], known: &[&str]) -> Option<String> {
    let mut folders = groups(text)?;
    // (a folder that is a list of apps, or one of COSMIC's that the person
    // added the app to)
    let placed: Vec<String> = folders
        .iter()
        .flat_map(|folder| match &folder.filter {
            FilterType::AppIds(ids) => ids.clone(),
            FilterType::Categories { include, .. } => include.clone(),
            FilterType::None => Vec::new(),
        })
        .collect();
    let new = |id: &&String| !known.contains(&id.as_str());
    let mut changed = false;
    for theirs in system {
        let Some(mine) = counterpart(&mut folders, theirs) else {
            continue;
        };
        match (&theirs.filter, &mut mine.filter) {
            (FilterType::AppIds(ids), FilterType::AppIds(my_apps)) => {
                for id in ids.iter().filter(new).filter(|id| !placed.contains(id)) {
                    my_apps.push(id.clone());
                    changed = true;
                }
            }
            (
                FilterType::Categories {
                    exclude, include, ..
                },
                FilterType::Categories {
                    exclude: my_exclude,
                    include: my_include,
                    ..
                },
            ) => {
                for id in exclude.iter().filter(new) {
                    if !my_exclude.contains(id) && !my_include.contains(id) {
                        my_exclude.push(id.clone());
                        changed = true;
                    }
                }
                for id in include.iter().filter(new) {
                    if !my_include.contains(id) && !my_exclude.contains(id) {
                        my_include.push(id.clone());
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }
    if !changed {
        return Some(text.to_owned());
    }
    to_text(&folders)
}

/// This account's folder that is the system's `folder`: the one with its
/// name and kind, else (renamed) the list of apps holding most of its apps
fn counterpart<'a>(folders: &'a mut [AppGroup], folder: &AppGroup) -> Option<&'a mut AppGroup> {
    let same_kind = |group: &AppGroup| {
        std::mem::discriminant(&group.filter) == std::mem::discriminant(&folder.filter)
    };
    let index = folders
        .iter()
        .position(|group| group.name == folder.name && same_kind(group))
        .or_else(|| {
            let FilterType::AppIds(ids) = &folder.filter else {
                return None;
            };
            folders
                .iter()
                .enumerate()
                .filter_map(|(index, group)| match &group.filter {
                    FilterType::AppIds(mine) => {
                        Some((mine.iter().filter(|id| ids.contains(id)).count(), index))
                    }
                    _ => None,
                })
                .filter(|&(shared, _)| shared > 0)
                .max_by_key(|&(shared, index)| (shared, std::cmp::Reverse(index)))
                .map(|(_, index)| index)
        })?;
    folders.get_mut(index)
}

/// Every app id the folders name, sorted
fn app_ids(folders: &[AppGroup]) -> Vec<String> {
    let mut ids: Vec<String> = folders
        .iter()
        .flat_map(|folder| match &folder.filter {
            FilterType::AppIds(ids) => ids.clone(),
            FilterType::Categories {
                exclude, include, ..
            } => [exclude.as_slice(), include.as_slice()].concat(),
            FilterType::None => Vec::new(),
        })
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

/// A groups file's text
fn to_text(folders: &[AppGroup]) -> Option<String> {
    ron::ser::to_string_pretty(folders, ron::ser::PrettyConfig::new())
        .ok()
        .map(|text| text + "\n")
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
/// unchanged when it already is as wanted. None when they cannot be read.
/// A name Sterenn OS gave the folder (another language, an older version)
/// becomes this one. A name the person chose stays.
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
    to_text(&folders)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system's folders (system_files) read with the App Library's
    /// types: a COSMIC that changes their format fails here
    fn system_groups() -> String {
        let path = Path::new(sterenn_apps::WORKSPACE)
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

    /// Emptied by a full disk: the system's folders are back
    #[test]
    fn an_empty_file_is_no_folders() {
        let host = sterenn_apps::host::Host::new("webapp-folder-empty");
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        host.write(&format!("/usr/share/{GROUPS}"), &system_groups());
        let mine = format!("/home/lea/.config/{GROUPS}");
        assert!(!update_folder());
        host.write(&mine, "");
        assert!(update_folder() && !host.exists(&mine));
        assert!(!update_folder());
        // One of its own stays, and is written whole
        let own = with_folder(&system_groups(), false, "x").unwrap();
        host.write(&mine, &own.replacen("name: \"", "name: \"My ", 1));
        assert!(!update_folder() && host.exists(&mine));
        assert!(save(&host.path(&mine), None, "[]"));
        assert_eq!(std::fs::read_to_string(host.path(&mine)).unwrap(), "[]");
        assert!(!host.exists(&format!("{mine}.tmp")));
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
    /// "Applications web" of the older versions, another language). The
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

    const BOARD: &str = "io.github.sterenn_os.Board";
    const DOWNLOADS: &str = "io.github.sterenn_os.Downloads";
    const SKY: &str = "io.github.sterenn_os.Sky";
    const UPDATES: &str = "io.github.sterenn_os.Updates";

    /// The system's folders as an account kept them before some of our
    /// apps came: without them, and with the web apps' folder (why that
    /// account has its own copy)
    fn older_copy(system: &str, newer: &[&str]) -> Vec<AppGroup> {
        let mut folders = groups(system).unwrap();
        for folder in &mut folders {
            match &mut folder.filter {
                FilterType::AppIds(ids) => ids.retain(|id| !newer.contains(&id.as_str())),
                FilterType::Categories { exclude, .. } => {
                    exclude.retain(|id| !newer.contains(&id.as_str()));
                }
                FilterType::None => {}
            }
        }
        groups(&with_folder(&to_text(&folders).unwrap(), true, "Applis web").unwrap()).unwrap()
    }

    fn folder<'a>(folders: &'a [AppGroup], name: &str) -> &'a FilterType {
        &folders
            .iter()
            .find(|folder| folder.name == name)
            .unwrap()
            .filter
    }

    fn apps(filter: &FilterType) -> &[String] {
        match filter {
            FilterType::AppIds(ids) => ids,
            _ => panic!("not a list of apps: {filter:?}"),
        }
    }

    fn excluded(filter: &FilterType) -> &[String] {
        match filter {
            FilterType::Categories { exclude, .. } => exclude,
            _ => panic!("not one of COSMIC's folders: {filter:?}"),
        }
    }

    /// What an account's own copy lacks of the system's comes in: our new
    /// apps in our folder, out of Utilities. The rest stays as it was
    #[test]
    fn brings_the_new_apps_into_an_own_copy() {
        let text = system_groups();
        let system = groups(&text).unwrap();
        let older = to_text(&older_copy(&text, &[BOARD, DOWNLOADS, SKY])).unwrap();
        let caught_up = with_new_apps(&older, &system, &[]).unwrap();
        let folders = groups(&caught_up).unwrap();
        assert_eq!(folders.len(), system.len() + 1);
        for (mine, theirs) in folders.iter().zip(&system) {
            assert_eq!(mine.name, theirs.name);
            assert_eq!(
                app_ids(std::slice::from_ref(mine)),
                app_ids(std::slice::from_ref(theirs)),
                "{}",
                mine.name
            );
        }
        assert!(excluded(folder(&folders, "cosmic-utilities")).contains(&BOARD.to_owned()));
        assert!(is_web_apps(folders.last().unwrap()));
        // Once is enough. Nothing comes again once known
        assert_eq!(with_new_apps(&caught_up, &system, &[]).unwrap(), caught_up);
        let known = app_ids(&system);
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        assert_eq!(with_new_apps(&older, &system, &known).unwrap(), older);
        assert_eq!(with_new_apps("not a list", &system, &[]), None);
    }

    /// An app the person moved stays where they put it: out of our folder,
    /// in a folder of their own, back in COSMIC's Utilities
    #[test]
    fn leaves_the_apps_the_person_moved() {
        let text = system_groups();
        let system = groups(&text).unwrap();
        let mut folders = older_copy(&text, &[BOARD, DOWNLOADS]);
        if let FilterType::AppIds(ids) = &mut folders[0].filter {
            ids.retain(|id| id != UPDATES);
        }
        if let Some(FilterType::Categories { include, .. }) = folders
            .iter_mut()
            .find(|folder| folder.name == "cosmic-utilities")
            .map(|folder| &mut folder.filter)
        {
            include.push(BOARD.to_owned());
        }
        folders.push(AppGroup {
            name: "Internet".to_owned(),
            icon: "folder-symbolic".to_owned(),
            filter: FilterType::AppIds(vec![DOWNLOADS.to_owned()]),
        });
        let theirs = to_text(&folders).unwrap();
        let known = app_ids(&system);
        let known: Vec<&str> = known
            .iter()
            .map(String::as_str)
            .filter(|id| ![BOARD, DOWNLOADS].contains(id))
            .collect();
        assert_eq!(with_new_apps(&theirs, &system, &known).unwrap(), theirs);
    }

    /// Our folder renamed by the person is still ours
    #[test]
    fn finds_our_folder_renamed() {
        let text = system_groups();
        let system = groups(&text).unwrap();
        let mut folders = older_copy(&text, &[SKY]);
        folders[0].name = "Mes outils".to_owned();
        let caught_up = with_new_apps(&to_text(&folders).unwrap(), &system, &[]).unwrap();
        let folders = groups(&caught_up).unwrap();
        assert!(apps(folder(&folders, "Mes outils")).contains(&SKY.to_owned()));
    }

    /// Whether a folder shows an app (cosmic-applibrary's AppGroup::matches)
    fn shows(folder: &AppGroup, id: &str, categories: &[&str]) -> bool {
        match &folder.filter {
            FilterType::AppIds(ids) => ids.iter().any(|app| app == id),
            FilterType::Categories {
                categories: wanted,
                exclude,
                include,
            } => {
                (wanted
                    .iter()
                    .any(|wanted| categories.iter().any(|c| c.eq_ignore_ascii_case(wanted)))
                    && !exclude.iter().any(|app| app == id))
                    || include.iter().any(|app| app == id)
            }
            FilterType::None => true,
        }
    }

    /// Every launcher of ours that the app list shows is in our folder, and
    /// in none of COSMIC's (it would show twice)
    #[test]
    fn every_launcher_shows_in_our_folder_only() {
        let folders = groups(&system_groups()).unwrap();
        let dir =
            Path::new(sterenn_apps::WORKSPACE).join("../../system_files/usr/share/applications");
        let entries =
            std::fs::read_dir(&dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display()));
        let mut checked = 0;
        for entry in entries {
            let path = entry.unwrap().path();
            let file = path.file_name().unwrap().to_string_lossy().into_owned();
            let Some(id) = file.strip_suffix(".desktop") else {
                continue;
            };
            if !id.starts_with("io.github.sterenn_os.") && id != "documentation" {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            // (the launcher's own keys, not its actions')
            let keys: Vec<&str> = text
                .lines()
                .skip_while(|line| *line != "[Desktop Entry]")
                .skip(1)
                .take_while(|line| !line.starts_with('['))
                .collect();
            if keys.contains(&"NoDisplay=true") {
                continue;
            }
            let categories: Vec<&str> = keys
                .iter()
                .find_map(|line| line.strip_prefix("Categories="))
                .unwrap_or_default()
                .split(';')
                .filter(|category| !category.is_empty())
                .collect();
            let shown: Vec<&str> = folders
                .iter()
                .filter(|folder| shows(folder, id, &categories))
                .map(|folder| folder.name.as_str())
                .collect();
            assert_eq!(shown, ["Sterenn OS"], "{id} in the app list's folders");
            checked += 1;
        }
        assert!(checked >= 10, "{checked} launchers in {}", dir.display());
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
