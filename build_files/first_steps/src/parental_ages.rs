// Parental controls: the suggested age of the applications, the one each
// declares in the app store (its OARS content rating), counted as Flathub
// shows it. It describes what the application itself shows, not what it
// lets a child open: a web browser is for all ages. Flatpaks only.

use std::collections::BTreeMap;
use std::path::Path;
use sterenn_apps::parental_apps::App;

/// Where the system's Flatpaks are installed
const FLATPAKS: &str = "/var/lib/flatpak/app";

/// The ages a pill shows from (Flathub's least is "3+": for all ages)
pub(super) const SHOWN_FROM: u8 = 4;

/// The age each OARS attribute asks for, when none, mild, moderate or
/// intense (libappstream's table, as-content-rating.c)
const AGES: &[(&str, [u8; 4])] = &[
    ("violence-cartoon", [0, 3, 4, 6]),
    ("violence-fantasy", [0, 3, 7, 8]),
    ("violence-realistic", [0, 4, 9, 14]),
    ("violence-bloodshed", [0, 9, 11, 18]),
    ("violence-sexual", [0, 18, 18, 18]),
    ("drugs-alcohol", [0, 11, 13, 16]),
    ("drugs-narcotics", [0, 12, 14, 17]),
    ("drugs-tobacco", [0, 10, 13, 13]),
    ("sex-nudity", [0, 12, 14, 14]),
    ("sex-themes", [0, 13, 14, 15]),
    ("language-profanity", [0, 8, 11, 14]),
    ("language-humor", [0, 3, 8, 14]),
    ("language-discrimination", [0, 9, 10, 11]),
    ("money-advertising", [0, 7, 8, 10]),
    ("money-gambling", [0, 7, 10, 18]),
    ("money-purchasing", [0, 12, 14, 15]),
    ("social-chat", [0, 4, 10, 13]),
    ("social-audio", [0, 15, 15, 15]),
    ("social-contacts", [0, 12, 12, 12]),
    ("social-info", [0, 0, 13, 13]),
    ("social-location", [0, 13, 13, 13]),
    ("sex-homosexuality", [0, 13, 14, 15]),
    ("sex-prostitution", [0, 12, 14, 18]),
    ("sex-adultery", [0, 8, 10, 18]),
    ("sex-appearance", [0, 10, 10, 15]),
    ("violence-worship", [0, 13, 15, 18]),
    ("violence-desecration", [0, 13, 15, 18]),
    ("violence-slavery", [0, 13, 15, 18]),
];

const LEVELS: [&str; 4] = ["none", "mild", "moderate", "intense"];

/// The suggested age of the applications installed as Flatpaks, by
/// launcher id. None for those without a content rating
pub(super) fn ages(apps: &[App]) -> BTreeMap<String, u8> {
    apps.iter()
        .filter_map(|app| {
            let flatpak = app.flatpak.as_deref()?;
            let age = age_of(&metainfo(&crate::host::file(FLATPAKS), flatpak)?)?;
            Some((app.id.clone(), age))
        })
        .collect()
}

/// A Flatpak's own metainfo file (older ones say appdata)
fn metainfo(root: &Path, id: &str) -> Option<String> {
    let share = root.join(id).join("current/active/files/share");
    ["metainfo", "appdata"].iter().find_map(|dir| {
        ["metainfo", "appdata"].iter().find_map(|kind| {
            std::fs::read_to_string(share.join(dir).join(format!("{id}.{kind}.xml"))).ok()
        })
    })
}

/// The age a metainfo file's content rating asks for: the highest of its
/// attributes. None without an OARS rating
fn age_of(xml: &str) -> Option<u8> {
    let document = roxmltree::Document::parse(xml).ok()?;
    let rating = document
        .root_element()
        .children()
        .find(|node| node.has_tag_name("content_rating"))?;
    if !matches!(rating.attribute("type"), Some("oars-1.0" | "oars-1.1")) {
        return None;
    }
    let age = rating
        .children()
        .filter(|node| node.has_tag_name("content_attribute"))
        .filter_map(|node| {
            let (_, ages) = AGES
                .iter()
                .find(|(id, _)| node.attribute("id") == Some(*id))?;
            let level = node.text()?.trim();
            Some(ages[LEVELS.iter().position(|known| *known == level)?])
        })
        .max();
    Some(age.unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn component(rating: &str) -> String {
        format!(
            "<?xml version=\"1.0\"?>\n<!-- a comment -->\n<component type=\"desktop-application\">\n<id>org.example.App</id>\n{rating}\n</component>"
        )
    }

    #[test]
    fn ages_as_flathub_counts_them() {
        // Chat, calls and purchases: Flathub says 15+
        let chat = component(
            "<content_rating type=\"oars-1.1\">\n<content_attribute id=\"social-chat\">intense</content_attribute>\n<content_attribute id=\"social-audio\">intense</content_attribute>\n<content_attribute id=\"money-purchasing\"> intense </content_attribute>\n</content_rating>",
        );
        assert_eq!(age_of(&chat), Some(15));
        let cartoon = component(
            "<content_rating type=\"oars-1.0\"><content_attribute id=\"violence-cartoon\">moderate</content_attribute><content_attribute id=\"unknown-key\">intense</content_attribute></content_rating>",
        );
        assert_eq!(age_of(&cartoon), Some(4));
        // Rated, with nothing to say: all ages
        assert_eq!(
            age_of(&component("<content_rating type=\"oars-1.1\"/>")),
            Some(0)
        );
        // Not rated
        assert_eq!(age_of(&component("")), None);
        assert_eq!(age_of(&component("<content_rating/>")), None);
        assert_eq!(age_of("not xml"), None);
    }

    #[test]
    fn every_attribute_once() {
        for (i, (id, ages)) in AGES.iter().enumerate() {
            assert!(AGES[i + 1..].iter().all(|(other, _)| other != id), "{id}");
            assert!(ages.windows(2).all(|pair| pair[0] <= pair[1]), "{id}");
        }
    }

    #[test]
    fn a_flatpak_metainfo_file() {
        let root = std::env::temp_dir().join(format!("sterenn-ages-{}", std::process::id()));
        let share = root.join("org.example.App/current/active/files/share/appdata");
        std::fs::create_dir_all(&share).unwrap();
        std::fs::write(
            share.join("org.example.App.appdata.xml"),
            component("<content_rating type=\"oars-1.1\"/>"),
        )
        .unwrap();
        assert!(metainfo(&root, "org.example.App").is_some());
        assert!(metainfo(&root, "org.example.Other").is_none());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
