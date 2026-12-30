// Control Center: what needs attention outside the page shown, at the
// top of The essentials (tools_menu.rs): a card that says it in plain
// words, with the button that does it and "Later". With more than one, the
// most urgent, the next one named under it. The window lists what needs
// attention (tools_status.rs). A tool's own row says its warning, with
// "Later" too. "Later" puts a warning aside for a week, the card's and the
// row's: the row's caption then shows without the warning color (a family
// that does not want backups is not warned forever). An offer (NVIDIA's
// driver) has the card too, without that color, until "No thanks".

use super::*;
use crate::i18n::tr_n;
use std::collections::BTreeMap;

pub const TEXTS: &[&str] = &[
    "Later",
    "No thanks",
    "Also: {}",
    ASIDE,
    TURNED_DOWN,
    // (the backups')
    "Your files are not protected yet",
    "The backup’s settings could not be read.",
    "Set it up again with the same drive and password: the copies already on it are kept.",
    "The family’s files are only on this computer.",
    "Your last backup is {} day old",
    "Your last backup is {} days old",
    "Plug in the drive your copies go to.",
    "Plug in the drive “{}”: the copy is made again by itself.",
    "The family backup has no copy yet",
    "Plug in the drive “{}”: the copy starts by itself.",
    "The backup drive is full",
    "“{}” holds no copies of this backup",
    "Plug in the right drive, or start a new backup on this one.",
    "The family backup does not work",
    "Try Back up now in Protect your files.",
    "The copies on “{}” are damaged",
    "Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.",
    "The backup drive is almost full",
    "{} left on “{}”: free up room on it, or choose a bigger drive.",
    "Free up room on “{}”, or choose another drive.",
];

/// How long "Later" puts a tool's warning aside
const LATER: u64 = 7 * 86_400;
/// An offer turned down does not come back
const NEVER: u64 = u64::MAX;

/// Something that needs attention, said in plain words (tools_status.rs):
/// its tool, a sentence, a second line, its button (a text of the
/// catalogs) and what the button does
#[derive(Clone, Debug)]
pub struct Alert {
    pub tool: Tool,
    pub title: String,
    pub caption: String,
    pub button: &'static str,
    pub action: Message,
    /// Something to take or leave (Summary::Offers), not a warning: "No
    /// thanks" in place of "Later"
    pub offer: bool,
}

impl Alert {
    /// Whether its card has the page's suggested button: an offer leaves it
    /// to a row that `warns`
    pub fn suggested(&self, warns: bool) -> bool {
        !(self.offer && warns)
    }

    /// The quiet button beside its own, and what it does
    pub fn leave(&self) -> (&'static str, Message) {
        if self.offer {
            ("No thanks", Message::NoThanks(self.tool))
        } else {
            ("Later", Message::Later(self.tool))
        }
    }
}

/// Said in place of what was just put aside or turned down
const ASIDE: &str = "Put aside for a week.";
const TURNED_DOWN: &str = "You will find it in Your computer.";

/// The name of a tool's offer among what is put aside: its warnings keep
/// their own
fn offer_of(tool: Tool) -> String {
    format!("{}-offer", tool.name())
}

/// The buttons an alert can have: one kept for the next window
/// (overview_kept.rs) finds its text of the catalogs again here
pub const BUTTONS: &[&str] = &["Open", "Set up", "Free up space", "Repair"];

/// Two alerts that say the same (what their button does follows from it)
impl PartialEq for Alert {
    fn eq(&self, other: &Self) -> bool {
        (self.tool, &self.title, &self.caption, self.button)
            == (other.tool, &other.title, &other.caption, other.button)
    }
}

/// The warnings put aside (tool's name: until when, in seconds since 1970),
/// in the state folder
fn later_path() -> PathBuf {
    crate::system::xdg("XDG_STATE_HOME", ".local/state").join("sterenn/toolbox-later.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |now| now.as_secs())
}

/// The warnings still put aside (a small file, read before the first frame)
pub fn read_later() -> BTreeMap<String, u64> {
    let now = now();
    std::fs::read_to_string(later_path())
        .ok()
        .and_then(|text| serde_json::from_str::<BTreeMap<String, u64>>(&text).ok())
        .unwrap_or_default()
        .into_iter()
        // (further than that, the clock was ahead when it was put aside)
        .filter(|(_, until)| *until == NEVER || (1..=LATER).contains(&until.saturating_sub(now)))
        .collect()
}

/// Keeps the warnings put aside, in the background
fn keep_later(later: &BTreeMap<String, u64>) {
    let later = later.clone();
    std::thread::spawn(move || {
        let path = later_path();
        let new = path.with_extension("json.new");
        let written = path
            .parent()
            .is_some_and(|dir| std::fs::create_dir_all(dir).is_ok())
            && serde_json::to_vec(&later).is_ok_and(|json| std::fs::write(&new, json).is_ok())
            && std::fs::rename(&new, &path).is_ok();
        if !written {
            eprintln!(
                "Could not keep the warnings put aside in {}",
                path.display()
            );
        }
    });
}

/// A first letter in lower case, after "Also:" (not in German, where
/// nouns and the polite "Ihre" keep theirs)
fn continued(sentence: &str) -> String {
    // ("NVIDIA’s own driver" keeps its name)
    let name = sentence.chars().nth(1).is_some_and(char::is_uppercase);
    if name || crate::i18n::rules().is_some_and(|language| language.capital_nouns) {
        return sentence.to_owned();
    }
    let mut chars = sentence.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// "Also: updates are paused": the alert that comes after the first one
fn also(next: &Alert) -> String {
    tr("Also: {}").replacen("{}", &continued(&next.title), 1)
}

/// What the family backup needs, once set up: its drive back after two
/// weeks, room on it, or a first copy that did not end
fn family_alert(family: &Family) -> Option<Alert> {
    let name = &family.config.name;
    let (title, caption) = match family.days() {
        _ if family.state.copying => return None,
        _ if family.damaged() => (
            fill(tr("The copies on “{}” are damaged"), name),
            tr("Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.").to_owned(),
        ),
        _ if family.state.problem == Some(Problem::Other) => (
            fill(tr("“{}” holds no copies of this backup"), name),
            tr("Plug in the right drive, or start a new backup on this one.").to_owned(),
        ),
        _ if family.state.problem == Some(Problem::Full) => (
            tr("The backup drive is full").to_owned(),
            fill(tr("Free up room on “{}”, or choose another drive."), name),
        ),
        _ if family.failing() => (
            tr("The family backup does not work").to_owned(),
            tr("Try Back up now in Protect your files.").to_owned(),
        ),
        // (right after the set-up, the first copy runs: no alert)
        None if family.state.problem.is_some() => (
            tr("The family backup has no copy yet").to_owned(),
            fill(
                tr("Plug in the drive “{}”: the copy starts by itself."),
                name,
            ),
        ),
        Some(days) if days > BACKUP_DAYS => (
            fill(
                tr_n(
                    "Your last backup is {} day old",
                    "Your last backup is {} days old",
                    days,
                ),
                &days.to_string(),
            ),
            fill(
                tr("Plug in the drive “{}”: the copy is made again by itself."),
                name,
            ),
        ),
        _ if family.incomplete() => crate::tools_backup::files_missing(family),
        _ if family.almost_full() => (
            tr("The backup drive is almost full").to_owned(),
            crate::tools_backup::room_left(family),
        ),
        _ => return None,
    };
    Some(Alert {
        tool: Tool::Backup,
        title,
        caption,
        button: "Open",
        action: Message::Go(Tool::Backup),
        offer: false,
    })
}

impl Page {
    /// The alerts of the tools whose facts are read here (tools_status.rs):
    /// the backups, the disk space
    pub fn own_alert(&self, tool: Tool) -> Option<Alert> {
        let facts = self.facts.as_ref()?;
        match tool {
            // (a parent's matter: overview.rs, for_account)
            Tool::Backup if crate::tools_account::child() => None,
            Tool::Backup => match (&facts.family, &facts.backup) {
                (Some(family), _) => family_alert(family),
                (None, _) if facts.lost => Some(Alert {
                    tool,
                    title: tr("The backup’s settings could not be read.")
                        .trim_end_matches('.')
                        .to_owned(),
                    caption: tr("Set it up again with the same drive and password: the copies already on it are kept.")
                        .to_owned(),
                    button: "Set up",
                    action: Message::Backups,
                    offer: false,
                }),
                // The Backups app's copy of this account (its row on
                // Protect your files opens the app)
                (None, Some(Backup::Last(days))) if *days > BACKUP_DAYS => Some(Alert {
                    tool,
                    title: fill(
                        tr_n(
                            "Your last backup is {} day old",
                            "Your last backup is {} days old",
                            *days,
                        ),
                        &days.to_string(),
                    ),
                    caption: tr("Plug in the drive your copies go to.").to_owned(),
                    button: "Open",
                    action: Message::Go(tool),
                    offer: false,
                }),
                (None, Some(Backup::Last(_))) => None,
                (None, _) => Some(Alert {
                    tool,
                    title: tr("Your files are not protected yet").to_owned(),
                    caption: tr("The family’s files are only on this computer.")
                        .to_owned(),
                    button: "Set up",
                    action: Message::Backups,
                    offer: false,
                }),
            },
            Tool::Space => {
                let disk = facts.disk.as_ref().filter(|disk| almost_full(disk))?;
                Some(Alert {
                    tool,
                    title: fill(
                        tr("The disk is almost full: {} free"),
                        &crate::units::size(disk.free),
                    ),
                    caption: tr("Free up space removes what is unused. Your files stay.")
                        .to_owned(),
                    button: "Free up space",
                    action: Message::Go(Tool::Space),
                    offer: false,
                })
            }
            _ => None,
        }
    }

    /// "Later" on a tool's warning: aside for a week
    pub(super) fn put_aside(&mut self, tool: Tool) {
        self.leave(tool.name().to_owned(), now() + LATER, (tool, ASIDE));
    }

    /// "No thanks" on a tool's offer
    pub(super) fn turn_down(&mut self, tool: Tool) {
        self.leave(offer_of(tool), NEVER, (tool, TURNED_DOWN));
    }

    fn leave(&mut self, name: String, until: u64, held: (Tool, &'static str)) {
        self.later.insert(name, until);
        keep_later(&self.later);
        self.held = Some(held);
    }

    /// Another page shown: the card of a warning just put aside goes
    pub fn page_left(&mut self) {
        self.held = None;
    }

    /// What was just put aside, whose card stays until the page changes, and
    /// what it says then
    pub fn held(&self) -> Option<(Tool, &'static str)> {
        self.held
    }

    /// Whether a tool's warning is put aside (tools_menu.rs shows its row
    /// without the warning color)
    pub fn is_aside(&self, tool: Tool) -> bool {
        self.is_left(tool.name())
    }

    /// Whether an alert is put aside, or an offer turned down
    pub fn hides(&self, alert: &Alert) -> bool {
        if alert.offer {
            self.is_left(&offer_of(alert.tool))
        } else {
            self.is_aside(alert.tool)
        }
    }

    fn is_left(&self, name: &str) -> bool {
        self.later.get(name).is_some_and(|until| *until > now())
    }

    /// The card of what needs attention: the first alert not put aside,
    /// the next one named under it (None: nothing, or all put aside)
    pub fn alert_view<'a>(
        &'a self,
        alerts: &[Alert],
        suggested: bool,
    ) -> Option<Element<'a, Message>> {
        let mut shown = alerts.iter().filter(|alert| !self.hides(alert));
        let first = shown.next()?;
        let next = shown.next().map(also);
        Some(alert_card(first, next, suggested))
    }
}

/// A card's frame, as wide as the page
fn card<'a>(content: Element<'a, Message>, warns: bool) -> Element<'a, Message> {
    crate::style::status_card(content, warns, f32::INFINITY)
}

/// The card's symbol, its two lines, its buttons
fn card_row<'a>(
    symbol: Element<'a, Message>,
    title: String,
    caption: Element<'a, Message>,
    buttons: Element<'a, Message>,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing { space_s, .. } = theme::spacing();
    widget::row::with_capacity(3)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(symbol)
        .push(
            widget::column::with_capacity(2)
                .push(row_title(title).ellipsize(ONE_LINE))
                .push(caption)
                .width(Length::Fill),
        )
        .push(buttons)
        .into()
}

/// The most urgent alert, the next one named under it
fn alert_card<'a>(alert: &Alert, next: Option<String>, suggested: bool) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let caption: Element<'a, Message> = match next {
        None => dim_caption(alert.caption.clone())
            .ellipsize(ONE_LINE)
            .into(),
        // Named only: its row shows it too, and "Later" brings it here
        Some(also) => dim_caption(also).ellipsize(ONE_LINE).into(),
    };
    let (leave, left) = alert.leave();
    let open = if suggested {
        widget::button::suggested(tr(alert.button))
    } else {
        widget::button::standard(tr(alert.button))
    };
    let buttons = widget::row::with_capacity(2)
        .spacing(space_xxs)
        .align_y(Alignment::Center)
        .push(open.on_press(alert.action.clone()))
        .push(crate::style::quiet_button(tr(leave)).on_press(left));
    let symbol = if alert.offer {
        offer_symbol(alert)
    } else {
        warning(crate::common::symbol("dialog-warning-symbolic", 24).into())
    };
    card(
        card_row(
            symbol,
            alert.title.trim_end_matches('.').to_owned(),
            caption,
            buttons.into(),
        ),
        !alert.offer,
    )
}

/// The symbol of an offer's tool, as in its row
fn offer_symbol<'a>(alert: &Alert) -> Element<'a, Message> {
    crate::common::tool_icon(alert.tool.icon(), 32)
}

/// A warning just put aside: its card stays where it was, without the
/// warning color, its button kept and "Later" gone (as a row put aside)
pub fn held_card<'a>(alert: &Alert, said: &'static str) -> Element<'a, Message> {
    let symbol = if alert.offer {
        offer_symbol(alert)
    } else {
        crate::common::symbol("dialog-warning-symbolic", 24).into()
    };
    card(
        card_row(
            symbol,
            alert.title.trim_end_matches('.').to_owned(),
            dim_caption(tr(said)).ellipsize(ONE_LINE).into(),
            widget::button::standard(tr(alert.button))
                .on_press(alert.action.clone())
                .into(),
        ),
        false,
    )
}

/// A change that runs while the person is elsewhere (apps being
/// installed): a plain card, its spinner, what it does, and the way to its
/// page
pub fn working_card<'a>(tool: Tool, said: String) -> Element<'a, Message> {
    let row = widget::row::with_capacity(3)
        .spacing(theme::spacing().space_s)
        .align_y(Alignment::Center)
        .push(spinner())
        .push(
            text::body(said.trim_end_matches('.').to_owned())
                .ellipsize(ONE_LINE)
                .width(Length::Fill),
        )
        .push(widget::button::standard(tr("Open")).on_press(Message::Go(tool)));
    card(row.into(), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continues_a_sentence_in_lower_case() {
        if sterenn_apps::host::in_english(crate::i18n::language()) {
            assert_eq!(
                continued("Your files are not protected yet"),
                "your files are not protected yet"
            );
        }
        let named = "NVIDIA’s own driver is available";
        assert_eq!(continued(named), named);
        assert_eq!(continued(""), "");
    }

    /// The backups and the disk say what to do, each with its button.
    /// "Later" puts one warning aside for a while, not the others
    #[test]
    fn says_what_to_do_and_puts_it_aside() {
        let (mut page, _) = Page::new();
        page.later.clear();
        page.facts = Some(Facts {
            backup: Some(Backup::Never),
            family: None,
            lost: false,
            disk: Some(Disk {
                total: 100,
                used: 95,
                free: 5,
            }),
            requests: 0,
        });
        let backup = page.own_alert(Tool::Backup).expect("no backup alert");
        assert!(matches!(backup.action, Message::Backups));
        let space = page.own_alert(Tool::Space).expect("no disk space alert");
        assert!(matches!(space.action, Message::Go(Tool::Space)));
        assert!(BUTTONS.contains(&backup.button) && BUTTONS.contains(&space.button));
        page.facts = Some(Facts {
            backup: Some(Backup::Last(BACKUP_DAYS)),
            family: None,
            lost: false,
            disk: Some(Disk {
                total: 100,
                used: 50,
                free: 50,
            }),
            requests: 0,
        });
        assert!(page.own_alert(Tool::Backup).is_none());
        assert!(page.own_alert(Tool::Space).is_none());
        // (its settings unreadable: set up again, whatever the Backups app did)
        if let Some(facts) = page.facts.as_mut() {
            facts.lost = true;
        }
        let lost = page
            .own_alert(Tool::Backup)
            .expect("no alert for lost settings");
        assert!(matches!(lost.action, Message::Backups) && lost.button == "Set up");

        // (the map put_aside fills, without its file)
        page.later
            .insert(Tool::Backup.name().to_owned(), now() + LATER);
        page.later.insert(Tool::Space.name().to_owned(), now() - 1);
        assert!(page.is_aside(Tool::Backup));
        assert!(!page.is_aside(Tool::Space));
        assert!(!page.is_aside(Tool::Repair));

        // An offer turned down leaves the tool's later warnings
        let alert = |offer| Alert {
            tool: Tool::Nvidia,
            title: String::new(),
            caption: String::new(),
            button: "Open",
            action: Message::Go(Tool::Nvidia),
            offer,
        };
        assert!(alert(false).suggested(true));
        assert!(alert(true).suggested(false) && !alert(true).suggested(true));
        assert!(!page.hides(&alert(true)));
        page.later.insert(offer_of(Tool::Nvidia), NEVER);
        assert!(page.hides(&alert(true)) && !page.hides(&alert(false)));
    }

    /// A warning is put aside for a week at most, whatever the clock said
    /// then
    #[test]
    fn a_warning_put_aside_comes_back() {
        let host = sterenn_apps::host::Host::new("overview-later");
        host.unset_env("XDG_STATE_HOME");
        assert!(read_later().is_empty());
        let now = now();
        let text = format!(
            r#"{{"backup": {}, "space": {}, "repair": {}}}"#,
            now + LATER - 60,
            now - 1,
            now + LATER + 30 * 86_400
        );
        host.write("/home/lea/.local/state/sterenn/toolbox-later.json", &text);
        assert_eq!(read_later().into_keys().collect::<Vec<_>>(), ["backup"]);
    }

    /// The family backup warns only when something is to be done: its
    /// drive after two weeks, room on it, a first copy that did not end
    #[test]
    fn family_backup_warns_when_something_is_to_be_done() {
        use sterenn_apps::backup_status::{Config, State};
        let family = |last: Option<u64>, problem: Option<Problem>, copying: bool| Family {
            config: Config {
                disk: "1b2c-3d4e".to_owned(),
                name: "SanDisk Extreme".to_owned(),
                capacity: 1_000_000_000_000,
                left_out: Vec::new(),
                family: true,
                protected: true,
                computer: "marie-pc_3f9a1c".to_owned(),
            },
            state: State {
                copying,
                problem,
                ..State::default()
            },
            plugged: false,
            last: last.map(|days| (days, "18:02".to_owned())),
        };
        assert!(family_alert(&family(Some(1), None, false)).is_none());
        assert!(family_alert(&family(None, None, true)).is_none());
        // (set up a moment ago: the first copy is on its way)
        assert!(family_alert(&family(None, None, false)).is_none());
        assert!(family_alert(&family(None, Some(Problem::Gone), false)).is_some());
        assert!(family_alert(&family(Some(BACKUP_DAYS + 2), None, false)).is_some());
        // A drive without the copies. Copies that fail with it plugged in
        assert!(family_alert(&family(Some(1), Some(Problem::Other), false)).is_some());
        let mut failing = family(Some(3), Some(Problem::Failed), false);
        assert!(family_alert(&failing).is_none());
        failing.plugged = true;
        assert_eq!(
            family_alert(&failing).map(|alert| alert.title),
            Some(tr("The family backup does not work").to_owned())
        );
        let full = family_alert(&family(Some(1), Some(Problem::Full), false)).expect("no alert");
        assert!(matches!(full.action, Message::Go(Tool::Backup)));
        assert!(BUTTONS.contains(&full.button));
    }
}
