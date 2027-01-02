// Control Center (overview.rs): what the rows of the menu's pages said
// when they were last read in full, and what needed attention then, kept
// in the cache folder. The next window shows it from its first frame,
// while it reads what they say now, so that a text changes only when what
// it tells changed.

use super::*;

/// What the rows said last time (Remembered), in the cache folder
fn kept_path() -> PathBuf {
    crate::system::xdg("XDG_CACHE_HOME", ".cache").join("sterenn/toolbox.json")
}

/// What the rows said when they were last read in full, and what needed
/// attention, with how urgent each alert is (tools_status.rs)
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    pub tiles: Vec<(Tool, Summary)>,
    pub alerts: Vec<(u8, Alert)>,
}

/// The same in the file, in the window's language, on a system: the Update
/// and Go back tiles tell versions, which are other ones once the computer
/// restarted into a new version, or once a new one waits for the next
/// restart
#[derive(Debug, Default, serde::Deserialize, serde::Serialize)]
struct Remembered {
    language: String,
    system: String,
    tiles: Vec<(String, Summary)>,
    /// (a file can hold the tiles only)
    #[serde(default)]
    alerts: Vec<KeptAlert>,
}

/// An alert in the file: its tool and its button by name
#[derive(Debug, serde::Deserialize, serde::Serialize)]
struct KeptAlert {
    tool: String,
    rank: u8,
    title: String,
    caption: String,
    button: String,
    /// Its button opens the family backup's set-up, not only the tool's page
    backups: bool,
    #[serde(default)]
    offer: bool,
}

impl KeptAlert {
    fn of(rank: u8, alert: &Alert) -> Self {
        KeptAlert {
            tool: alert.tool.name().to_owned(),
            rank,
            title: alert.title.clone(),
            caption: alert.caption.clone(),
            button: alert.button.to_owned(),
            backups: matches!(alert.action, Message::Backups),
            offer: alert.offer,
        }
    }

    /// None: a tool or a button of another version
    fn alert(self) -> Option<(u8, Alert)> {
        let tool = tool_named(&self.tool)?;
        let button = status::button_named(&self.button)?;
        let action = if self.backups {
            Message::Backups
        } else {
            Message::Go(tool)
        };
        Some((
            self.rank,
            Alert {
                tool,
                title: self.title,
                caption: self.caption,
                button,
                action,
                offer: self.offer,
            },
        ))
    }
}

fn tool_named(name: &str) -> Option<Tool> {
    Tool::ALL.into_iter().find(|tool| tool.name() == name)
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

/// What the rows said last time, to show until what they say now is
/// read: nothing in another language. Update, Go back and the NVIDIA driver
/// only on the same system
pub fn kept() -> Kept {
    std::fs::read_to_string(kept_path())
        .map(|text| kept_from(&text, &language_now(), &system_now()))
        .unwrap_or_default()
}

fn kept_from(text: &str, language: &str, system: &str) -> Kept {
    let Ok(kept) = serde_json::from_str::<Remembered>(text) else {
        return Kept::default();
    };
    if kept.language != language {
        return Kept::default();
    }
    let same_system = kept.system == system;
    let here =
        |tool: &Tool| same_system || !matches!(tool, Tool::Update | Tool::Rollback | Tool::Nvidia);
    Kept {
        tiles: kept
            .tiles
            .into_iter()
            .filter_map(|(name, summary)| Some((tool_named(&name)?, summary)))
            .filter(|(tool, _)| here(tool))
            .collect(),
        alerts: kept
            .alerts
            .into_iter()
            .filter_map(KeptAlert::alert)
            .filter(|(_, alert)| here(&alert.tool))
            .collect(),
    }
}

/// What a tool's tile shows, from what it says `now`, whether that was
/// `read` since the window opened, and what it said last time (`kept`):
/// what it says once read. Until then what it said last time. Nothing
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

/// Keeps what the rows say for the next window, in the background. Not
/// what a preview shows (made-up states for screenshots).
pub fn keep(kept: &Kept) {
    if std::env::var_os("STERENN_TOOLS_PREVIEW").is_some()
        || std::env::var_os("STERENN_UPDATES_STATUS_JSON").is_some()
    {
        return;
    }
    let tiles = kept
        .tiles
        .iter()
        .map(|(tool, summary)| {
            // A change under way is over by the next window
            let summary = match summary {
                Summary::Working(_) => Summary::Unknown,
                other => other.clone(),
            };
            (tool.name().to_owned(), summary)
        })
        .collect();
    let alerts = kept
        .alerts
        .iter()
        .map(|(rank, alert)| KeptAlert::of(*rank, alert))
        .collect();
    std::thread::spawn(move || {
        let kept = Remembered {
            language: language_now(),
            system: system_now(),
            tiles,
            alerts,
        };
        let path = kept_path();
        let new = path.with_extension("json.new");
        let written = path
            .parent()
            .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && serde_json::to_vec(&kept).is_ok_and(|json| std::fs::write(&new, json).is_ok())
            && std::fs::rename(&new, &path).is_ok();
        if !written {
            eprintln!("Could not keep what the toolbox says in {}", path.display());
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
            alerts: Vec::new(),
        };
        let text = serde_json::to_string(&kept).unwrap();
        let tools = |language, system| {
            kept_from(&text, language, system)
                .tiles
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
        assert_eq!(kept_from("{", "fr", "45.20261129"), Kept::default());
    }

    #[test]
    fn keeps_what_needed_attention_with_the_tiles() {
        let alert = |tool: Tool, button: &'static str, action: Message| Alert {
            tool,
            title: "Its words".to_owned(),
            caption: "Its second line".to_owned(),
            button,
            action,
            offer: false,
        };
        let alerts = [
            (
                5,
                alert(Tool::Backup, "Set up the backup", Message::Backups),
            ),
            (6, alert(Tool::Update, "Open", Message::Go(Tool::Update))),
            (
                8,
                Alert {
                    offer: true,
                    ..alert(Tool::Nvidia, "Open", Message::Go(Tool::Nvidia))
                },
            ),
        ];
        let mut kept = Remembered {
            language: "en".to_owned(),
            system: "45.20261129".to_owned(),
            tiles: Vec::new(),
            alerts: alerts
                .iter()
                .map(|(rank, alert)| KeptAlert::of(*rank, alert))
                .collect(),
        };
        // A button of another version: its alert is not kept
        kept.alerts.push(KeptAlert {
            button: "Gone".to_owned(),
            ..KeptAlert::of(4, &alerts[1].1)
        });
        let text = serde_json::to_string(&kept).unwrap();
        let again = kept_from(&text, "en", "45.20261129").alerts;
        assert_eq!(again, alerts);
        assert!(again[2].1.offer && !again[1].1.offer);
        assert!(matches!(again[0].1.action, Message::Backups));
        assert!(matches!(again[1].1.action, Message::Go(Tool::Update)));
        // Another version started: Update and NVIDIA tell another one
        assert_eq!(kept_from(&text, "en", "45.20261130").alerts, alerts[..1]);
        // A file with the tiles only
        let older = r#"{"language":"en","system":"","tiles":[["space","Unknown"]]}"#;
        assert_eq!(kept_from(older, "en", "").tiles.len(), 1);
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
