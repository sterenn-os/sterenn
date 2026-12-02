// Sterenn OS Tools, the toolbox (overview.rs): where things stand, at the
// top, in a zone of a fixed height so that nothing under it moves as the
// window opens. All well: a green tick and a sentence. Something to do: a
// card that says it in plain words, with the button that does it and
// "Later"; with more than one, the most urgent, and the next one as a link.
// A new version ready for the next restart: the same card, without the
// warning color (it is not a problem). Nothing before the tiles are known.
// The window lists what needs attention (tools_status.rs); "Later" puts one
// aside for a week, the tool's tile with it: its caption then shows without
// the warning color (a family that does not want backups is not warned
// forever).

use super::*;
use std::collections::BTreeMap;

pub const TEXTS: &[&str] = &[
    "All is well.",
    "Sterenn OS looks after itself.",
    "Later",
    "Also: {}",
    "An update is ready",
    "It starts at the next restart. Nothing urgent.",
    "Restart",
];

/// The height of the zone: a card of two lines and its buttons (the
/// toolbox of a laptop with an NVIDIA card and other disks still fits
/// without scrolling in the window COSMIC opens on a 1080p screen, 693 px
/// high)
const STATUS_HEIGHT: f32 = 50.0;

/// The width of the card
const CARD_WIDTH: f32 = 720.0;

/// How long "Later" puts a tool's warning aside
const LATER: u64 = 7 * 86_400;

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
        .filter(|(_, until)| *until > now)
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
    if crate::i18n::language() == Some("de") {
        return sentence.to_owned();
    }
    let mut chars = sentence.chars();
    match chars.next() {
        Some(first) => first.to_lowercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Page {
    /// The alerts of the tools whose facts are read here (tools_status.rs):
    /// the backups, the disk space
    pub fn own_alert(&self, tool: Tool) -> Option<Alert> {
        let facts = self.facts.as_ref()?;
        match tool {
            Tool::Backup => match facts.backup.as_ref()? {
                Backup::Never => Some(Alert {
                    tool,
                    title: tr("Your files are not protected yet").to_owned(),
                    caption: tr(
                        "A USB drive is enough to keep a copy of them, made again every day.",
                    )
                    .to_owned(),
                    button: "Set up",
                    action: Message::Backups,
                }),
                Backup::Last(days) if *days > BACKUP_DAYS => Some(Alert {
                    tool,
                    title: fill(tr("Your last backup is {} days old"), &days.to_string()),
                    caption: tr("Plug in the drive your copies go to.").to_owned(),
                    button: "Open",
                    action: Message::Backups,
                }),
                Backup::Last(_) => None,
            },
            Tool::Space => {
                let disk = facts.disk.as_ref().filter(|disk| almost_full(disk))?;
                Some(Alert {
                    tool,
                    title: fill(
                        tr("The disk is almost full: {} free"),
                        &crate::units::size(disk.free),
                    ),
                    caption: tr(
                        "Free up space removes what nothing uses any more, without touching your files.",
                    )
                    .to_owned(),
                    button: "Free up space",
                    action: Message::Go(Tool::Space),
                })
            }
            _ => None,
        }
    }

    /// "Later" on a tool's warning: aside for a week
    pub(super) fn put_aside(&mut self, tool: Tool) {
        self.later.insert(tool.name().to_owned(), now() + LATER);
        keep_later(&self.later);
    }

    /// Whether a tool's warning is put aside (tools.rs shows its tile
    /// without the warning color)
    pub fn is_aside(&self, tool: Tool) -> bool {
        self.later
            .get(tool.name())
            .is_some_and(|until| *until > now())
    }

    /// The zone at the top: nothing until every tile says something, then
    /// the first alert not put aside, else a new version waiting, else all
    /// well
    pub(super) fn status_view<'a>(
        &'a self,
        alerts: &[Alert],
        staged: bool,
        settled: bool,
    ) -> Element<'a, Message> {
        let shown: Vec<&Alert> = alerts
            .iter()
            .filter(|alert| !self.is_aside(alert.tool))
            .collect();
        let content: Element<'a, Message> = if !settled {
            widget::space::horizontal().width(Length::Shrink).into()
        } else if let Some(first) = shown.first() {
            let next = shown.get(1).map(|next| (next.tool, continued(&next.title)));
            alert_card(first, next)
        } else if staged {
            staged_card()
        } else {
            all_well()
        };
        content
            .apply(widget::container)
            .center_x(Length::Fill)
            .center_y(Length::Fixed(STATUS_HEIGHT))
            .into()
    }
}

/// A card's frame: the tiles' background, a thin border (the warning
/// color for an alert)
fn card<'a>(content: Element<'a, Message>, warns: bool) -> Element<'a, Message> {
    let space_s = theme::spacing().space_s;
    content
        .apply(widget::container)
        .padding([6, space_s])
        .width(Length::Fill)
        .max_width(CARD_WIDTH)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let component = &theme.current_container().component;
            let mut border = if warns {
                cosmic.warning_color()
            } else {
                cosmic.on_bg_color()
            };
            border.alpha = if warns { 0.7 } else { 0.15 };
            cosmic::iced::widget::container::Style {
                background: Some(cosmic::iced::Color::from(component.base).into()),
                text_color: Some(component.on.into()),
                border: cosmic::iced::Border {
                    color: border.into(),
                    width: 1.0,
                    radius: cosmic.corner_radii.radius_s.into(),
                },
                ..Default::default()
            }
        }))
        .into()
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

/// The most urgent alert, the next one as a link under it
fn alert_card<'a>(alert: &Alert, next: Option<(Tool, String)>) -> Element<'a, Message> {
    let space_xxs = theme::spacing().space_xxs;
    let caption: Element<'a, Message> = match next {
        None => dim_caption(alert.caption.clone())
            .ellipsize(ONE_LINE)
            .into(),
        Some((tool, title)) => {
            let (before, after) = tr("Also: {}").split_once("{}").unwrap_or(("", ""));
            widget::row::with_capacity(3)
                .align_y(Alignment::Center)
                .push(dim_caption(before))
                .push(
                    widget::button::link(title)
                        .font_size(12)
                        .line_height(16)
                        .padding(0)
                        .on_press(Message::Go(tool)),
                )
                .push(dim_caption(after))
                .into()
        }
    };
    let buttons = widget::row::with_capacity(2)
        .spacing(space_xxs)
        .align_y(Alignment::Center)
        .push(widget::button::suggested(tr(alert.button)).on_press(alert.action.clone()))
        .push(widget::button::text(tr("Later")).on_press(Message::Later(alert.tool)));
    let symbol = warning(crate::common::symbol("dialog-warning-symbolic", 24).into());
    card(
        card_row(
            symbol,
            alert.title.trim_end_matches('.').to_owned(),
            caption,
            buttons.into(),
        ),
        true,
    )
}

/// A new version waits for the next restart: not a problem, no warning
/// color
fn staged_card<'a>() -> Element<'a, Message> {
    let symbol = crate::common::state_icon("software-update-available-symbolic", true);
    card(
        card_row(
            symbol,
            tr("An update is ready").to_owned(),
            dim_caption(tr("It starts at the next restart. Nothing urgent."))
                .ellipsize(ONE_LINE)
                .into(),
            widget::button::standard(tr("Restart"))
                .on_press(Message::Restart)
                .into(),
        ),
        false,
    )
}

/// All well: a green tick and a sentence, its first words stronger
fn all_well<'a>() -> Element<'a, Message> {
    let space_xs = theme::spacing().space_xs;
    let tick = crate::common::symbol("emblem-default-symbolic", 20)
        .apply(widget::container)
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().success_color().into()),
                ..Default::default()
            }
        }));
    widget::row::with_capacity(3)
        .spacing(space_xs)
        .align_y(Alignment::Center)
        .push(tick)
        .push(
            widget::row::with_capacity(2)
                .spacing(4)
                .push(text::heading(tr("All is well.")))
                .push(
                    text::body(tr("Sterenn OS looks after itself.")).class(theme::Text::Custom(
                        |theme| {
                            let mut color = theme.cosmic().on_bg_color();
                            color.alpha = 0.8;
                            cosmic::iced::widget::text::Style {
                                color: Some(color.into()),
                                ..Default::default()
                            }
                        },
                    )),
                ),
        )
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continues_a_sentence_in_lower_case() {
        if crate::i18n::language().is_none() {
            assert_eq!(
                continued("Your files are not protected yet"),
                "your files are not protected yet"
            );
        }
        assert_eq!(continued(""), "");
    }

    /// The backups and the disk say what to do, each with its button;
    /// "Later" puts one warning aside for a while, not the others
    #[test]
    fn says_what_to_do_and_puts_it_aside() {
        let (mut page, _) = Page::new();
        page.later.clear();
        page.facts = Some(Facts {
            backup: Some(Backup::Never),
            disk: Some(Disk {
                total: 100,
                used: 95,
                free: 5,
            }),
        });
        let backup = page.own_alert(Tool::Backup).expect("no backup alert");
        assert!(matches!(backup.action, Message::Backups));
        let space = page.own_alert(Tool::Space).expect("no disk space alert");
        assert!(matches!(space.action, Message::Go(Tool::Space)));
        assert!(BUTTONS.contains(&backup.button) && BUTTONS.contains(&space.button));
        page.facts = Some(Facts {
            backup: Some(Backup::Last(BACKUP_DAYS)),
            disk: Some(Disk {
                total: 100,
                used: 50,
                free: 50,
            }),
        });
        assert!(page.own_alert(Tool::Backup).is_none());
        assert!(page.own_alert(Tool::Space).is_none());

        // (the map put_aside fills, without its file)
        page.later
            .insert(Tool::Backup.name().to_owned(), now() + LATER);
        page.later.insert(Tool::Space.name().to_owned(), now() - 1);
        assert!(page.is_aside(Tool::Backup));
        assert!(!page.is_aside(Tool::Space));
        assert!(!page.is_aside(Tool::Repair));
    }
}
