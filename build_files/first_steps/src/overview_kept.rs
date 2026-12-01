// Sterenn OS Tools, the toolbox (overview.rs): what its tiles said when they
// were last read in full, kept in the cache folder. The next window shows it
// from its first frame, while it reads what they say now, so that a caption
// changes only when what it tells changed.

use super::*;

/// The kept tiles (Remembered), in the cache folder
fn kept_path() -> PathBuf {
    crate::system::xdg("XDG_CACHE_HOME", ".cache").join("sterenn/toolbox.json")
}

/// What the toolbox's tiles said when it was last read in full, in the
/// window's language, on a system: the Update and Go back tiles tell
/// versions, which are other ones once the computer restarted into a new
/// version, or once a new one waits for the next restart
#[derive(Debug, Default, serde::Deserialize, serde::Serialize)]
struct Remembered {
    language: String,
    system: String,
    tiles: Vec<(String, Summary)>,
}

/// The system as far as the Update and Go back tiles tell it: its version
/// (os-release), and whether a new one waits for the next restart (ostree's
/// file for it, in /run)
fn system_now() -> String {
    let version = crate::edition::image_version().unwrap_or_default();
    if Path::new("/run/ostree/staged-deployment").exists() {
        format!("{version} staged")
    } else {
        version
    }
}

fn language_now() -> String {
    crate::i18n::language().unwrap_or("en").to_owned()
}

/// What the tiles said last time, to show until what they say now is
/// read: nothing in another language; Update and Go back only on the same
/// system
pub fn kept_tiles() -> Vec<(Tool, Summary)> {
    std::fs::read_to_string(kept_path())
        .map(|text| kept_from(&text, &language_now(), &system_now()))
        .unwrap_or_default()
}

fn kept_from(text: &str, language: &str, system: &str) -> Vec<(Tool, Summary)> {
    let Ok(kept) = serde_json::from_str::<Remembered>(text) else {
        return Vec::new();
    };
    if kept.language != language {
        return Vec::new();
    }
    let same_system = kept.system == system;
    kept.tiles
        .into_iter()
        .filter_map(|(name, summary)| {
            let tool = Tool::ALL.into_iter().find(|tool| tool.name() == name)?;
            (same_system || !matches!(tool, Tool::Update | Tool::Rollback))
                .then_some((tool, summary))
        })
        .collect()
}

/// What a tool's tile shows, from what it says `now`, whether that was
/// `read` since the window opened, and what it said last time (`kept`):
/// what it says once read; until then what it said last time; nothing
/// before either (the first time on this computer). So a caption never goes
/// from one thing to another as the window opens, unless what it tells
/// changed since the last time. Which tiles are shown is known from the
/// first frame (more.rs, Page::deja_dup), whatever was kept.
pub fn tile_shown(now: Summary, read: bool, kept: Option<&Summary>) -> Summary {
    if now == Summary::Hidden || read {
        return now;
    }
    match kept {
        Some(Summary::Hidden) | None => Summary::Pending,
        Some(kept) => kept.clone(),
    }
}

/// Keeps what the tiles say for the next window, in the background. Not
/// what a preview shows (made-up states for screenshots).
pub fn keep_tiles(tiles: &[(Tool, Summary)]) {
    if std::env::var_os("STERENN_TOOLS_PREVIEW").is_some()
        || std::env::var_os("STERENN_UPDATES_STATUS_JSON").is_some()
    {
        return;
    }
    let tiles = tiles
        .iter()
        .map(|(tool, summary)| (tool.name().to_owned(), summary.clone()))
        .collect();
    std::thread::spawn(move || {
        let kept = Remembered {
            language: language_now(),
            system: system_now(),
            tiles,
        };
        let path = kept_path();
        let new = path.with_extension("json.new");
        let written = path
            .parent()
            .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && serde_json::to_vec(&kept).is_ok_and(|json| std::fs::write(&new, json).is_ok())
            && std::fs::rename(&new, &path).is_ok();
        if !written {
            eprintln!("Could not keep the toolbox's tiles in {}", path.display());
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_tiles_for_the_same_language_and_system() {
        let kept = Remembered {
            language: "fr".to_owned(),
            system: "45.20261129".to_owned(),
            tiles: vec![
                ("update".to_owned(), Summary::Says("À jour".to_owned())),
                (
                    "space".to_owned(),
                    Summary::Says("61,2 Go libres".to_owned()),
                ),
                ("rollback".to_owned(), Summary::Unknown),
                // A tool of an older version
                ("gone".to_owned(), Summary::Unknown),
            ],
        };
        let text = serde_json::to_string(&kept).unwrap();
        let tools = |language, system| {
            kept_from(&text, language, system)
                .into_iter()
                .map(|(tool, _)| tool)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            tools("fr", "45.20261129"),
            [Tool::Update, Tool::Space, Tool::Rollback]
        );
        // Another version started, or waits for the next restart: Update and
        // Go back tell other versions
        assert_eq!(tools("fr", "45.20261130"), [Tool::Space]);
        assert_eq!(tools("fr", "45.20261129 staged"), [Tool::Space]);
        assert!(tools("de", "45.20261129").is_empty());
        assert!(kept_from("{", "fr", "45.20261129").is_empty());
    }

    #[test]
    fn tiles_never_say_one_thing_then_another() {
        let says = |text: &str| Summary::Says(text.to_owned());
        // Read: what it says now
        assert_eq!(
            tile_shown(says("61,2 Go libres"), true, Some(&says("60 Go libres"))),
            says("61,2 Go libres")
        );
        // Not read yet: what it said last time, else nothing (not its usual
        // words, which the value would then replace)
        assert_eq!(
            tile_shown(Summary::Unknown, false, Some(&says("60 Go libres"))),
            says("60 Go libres")
        );
        assert_eq!(tile_shown(Summary::Unknown, false, None), Summary::Pending);
        assert_eq!(
            tile_shown(Summary::Unknown, false, Some(&Summary::Hidden)),
            Summary::Pending
        );
        // Not on this computer, whatever was kept
        assert_eq!(
            tile_shown(Summary::Hidden, false, Some(&says("Installed and in use."))),
            Summary::Hidden
        );
    }
}
