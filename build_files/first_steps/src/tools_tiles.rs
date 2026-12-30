// Control Center's other layout: a page of large tiles in place of the
// menu, for those who prefer to see everything at once, and the header
// bar's switch between the two. The menu until the account chooses the
// tiles. They come from the menu's own list (tool_list.rs): the tools of
// The essentials, saying how things are, then the other entries and COSMIC
// Settings. They open the menu's pages, with a way back to the tiles.

use super::*;
use crate::i18n::tr_n;
use overview::{Alert, ONE_LINE, said, symbol_of, warning};
use std::path::PathBuf;

pub(super) const TEXTS: &[&str] = &[
    "Menu",
    "Tiles",
    "Day to day",
    WITH_SETTINGS,
    "For experienced users",
    SETTINGS_CAPTION,
    "and {} other",
    "and {} others",
];

/// The groups of tiles after The essentials: each one's title and the menu's
/// entries it holds
pub(super) const GROUPS: [(&str, &[Section]); 3] = [
    (
        "Day to day",
        &[
            Section::Apps,
            Section::Look,
            Section::Devices,
            Section::Computer,
        ],
    ),
    (WITH_SETTINGS, &[Section::Trouble]),
    ("For experienced users", &[Section::Advanced]),
];
/// The group that COSMIC Settings joins
const WITH_SETTINGS: &str = "Help and settings";

pub(super) const SETTINGS_CAPTION: &str = "Screen, sound, Wi-Fi, accounts";

/// The way back to the tiles: The essentials' entry, which they replace
pub(super) const TO_TILES: Message = Message::Section(Section::Essentials);

/// The page's width: four tiles, with the names of the tools on one line in
/// every language
const WIDTH: f32 = 4.0 * TILE + 3.0 * GAP;
/// A tile's width at the window's default size, the least it gets
pub(super) const TILE: f32 = 221.0;
/// The space between two tiles (style::tile_grid)
const GAP: f32 = 12.0;
/// A tile's height: its symbol, its name, two lines under it
const HEIGHT: f32 = 127.0;
/// The room around a tile's content: above and under it, on its sides
pub(super) const PADDING: [u16; 2] = [9, 14];
/// libcosmic's border on both sides of the window's content
const BORDERS: f32 = 14.0;

fn file() -> PathBuf {
    system::config_dir().join("sterenn-tools/tiles")
}

/// How the window shows its pages
pub(super) struct Tiles {
    /// Tiles in place of the menu
    shown: bool,
    /// How many of them on a line
    per_line: usize,
}

impl Tiles {
    /// This account's choice, read once, when the window opens
    pub(super) fn load() -> Self {
        Tiles {
            shown: file().exists() || common::preview("tiles"),
            per_line: per_line(SIZE.0),
        }
    }

    pub(super) fn shown(&self) -> bool {
        self.shown
    }

    /// The window's new width (tools.rs)
    pub(super) fn fit(&mut self, window_width: f32) {
        self.per_line = per_line(window_width);
    }

    /// The header bar's switch: a list for the menu, a grid for the tiles
    pub(super) fn switch<'a>(&self) -> Element<'a, Message> {
        style::symbol_choice(
            [
                ("view-list-symbolic", tr("Menu")),
                ("view-grid-symbolic", tr("Tiles")),
            ],
            self.shown,
            Message::Tiles,
        )
    }
}

/// How many tiles a line of a window has: four, or two when it is narrow
/// (three would leave the fourth of a group alone under them)
fn per_line(window_width: f32) -> usize {
    if window_width < WIDTH + BORDERS { 2 } else { 4 }
}

impl App {
    /// The switch was pressed: kept for the next time, shown at once. The
    /// tiles come up themselves, the menu beside the page already open. Not
    /// saved: said in the dialog of what did not work.
    pub(super) fn set_tiles(&mut self, on: bool) -> Task<Message> {
        if let Err(error) = tools_details::save(&file(), on) {
            self.cards.push(
                Failed::new(
                    tr(if on { "Tiles" } else { "Menu" }),
                    failure::local(&error.to_string()),
                    Message::Tiles(on),
                )
                .into(),
            );
            return Task::none();
        }
        self.tiles.shown = on;
        self.show_menu(!on);
        if on {
            return self.route(TO_TILES);
        }
        // (the trial session has no essentials)
        if self.tool.is_none() && !tools_account::section_offered(self.section) {
            return self.route(Message::Section(Section::Apps));
        }
        self.select_entry();
        Task::none()
    }

    /// Shows libcosmic's side menu, or gives its room to the page
    pub(super) fn show_menu(&mut self, shown: bool) {
        self.core.nav_bar_set_toggled(shown);
        // (over the page of a narrow window only when it is asked for there)
        if shown && !self.core.is_condensed() {
            self.core.nav_bar_toggle_condensed();
        }
    }

    /// Whether the menu's entry shown is the page of tiles
    pub(super) fn on_tiles(&self) -> bool {
        self.tiles.shown && self.tool.is_none() && self.section == Section::Essentials
    }

    /// The page of tiles: how things are, then the tiles in a few groups, the
    /// tools for experienced users apart from the everyday ones
    pub(super) fn tiles_page(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_s, space_m, ..
        } = theme::spacing();
        let per_line = self.tiles.per_line;
        let alerts = self.alerts_of(|_| true);
        let essentials: Vec<Element<'_, Message>> = Section::Essentials
            .tools()
            .iter()
            .map(|&tool| (tool, self.row_summary(tool)))
            .filter(|(_, summary)| *summary != Summary::Hidden)
            .map(|(tool, summary)| tool_tile(tool, &summary))
            .collect();
        // (the trial session: nothing to keep an eye on, and few tiles)
        let trial = essentials.is_empty();
        let mut body = widget::column::with_capacity(4)
            .spacing(space_m)
            .push(self.tiles_header(alerts.as_deref(), trial));
        let alerts = alerts.unwrap_or_default();
        let mut groups = vec![("The essentials", essentials)];
        for (title, sections) in GROUPS {
            let mut tiles: Vec<Element<'_, Message>> = sections
                .iter()
                .filter(|section| tools_account::section_offered(**section))
                .map(|section| self.section_tile(*section, &alerts))
                .collect();
            if title == WITH_SETTINGS {
                tiles.push(settings_tile());
            }
            groups.push((title, tiles));
        }
        if trial {
            let tiles = groups.into_iter().flat_map(|(_, tiles)| tiles).collect();
            body = body.push(style::tile_grid(tiles, per_line));
        } else {
            groups.retain(|(_, tiles)| !tiles.is_empty());
            let mut groups = groups.into_iter().peekable();
            while let Some(group) = groups.next() {
                // Two small groups share a line
                let count = group.1.len();
                let beside = groups.next_if(|(_, next)| count + next.len() <= per_line);
                body = body.push(group_view(group, beside, per_line));
            }
        }
        // (narrow, the page scrolls: room for its bar beside the tiles)
        let sides = if per_line == 2 { space_s } else { 0 };
        let body = body.apply(widget::container).padding([0, sides]);
        frame(body.into(), None, WIDTH)
    }

    /// The page's header: the most urgent thing that needs attention, with
    /// its button and "Later", which a tile has no room for, else that all is
    /// well
    fn tiles_header(&self, alerts: Option<&[Alert]>, trial: bool) -> Element<'_, Message> {
        let mut buttons: Option<Element<'_, Message>> = None;
        let mut password = None;
        let said = match alerts {
            _ if trial => None,
            Some([first, rest @ ..]) => {
                let mut said = first.title.trim_end_matches('.').to_owned();
                // (counted only: their tiles say them)
                let others = tools_menu::warnings(rest);
                if others > 0 {
                    said = format!("{said} · {}", and_more(others));
                }
                let (leave, left) = first.leave();
                let act = widget::button::suggested(tr(first.button))
                    .on_press(Message::Overview(first.action.clone()))
                    .into();
                common::padlock_drawn();
                // (the row's button in the menu's layout has it too)
                let act = if matches!(first.action, overview::Message::Backups) {
                    common::admin_only(act)
                } else {
                    act
                };
                password = common::padlock_drawn()
                    .then(|| self.password_line())
                    .flatten();
                buttons = Some(
                    widget::row::with_capacity(2)
                        .spacing(theme::spacing().space_xxs)
                        .push(act)
                        .push(style::quiet_button(tr(leave)).on_press(Message::Overview(left)))
                        .into(),
                );
                let said = style::caption(said).wrapping(Wrapping::Word).into();
                Some(if first.offer { said } else { warning(said) })
            }
            Some([]) if let Some((_, said)) = self.overview.held() => {
                Some(dim_caption(tr(said)).into())
            }
            _ => Some(tools_menu::verdict(alerts.map(tools_menu::warnings))),
        };
        let mut under: Vec<Element<'_, Message>> = said.into_iter().chain(password).collect();
        // (narrow: the buttons under the words, or the title takes two lines)
        if self.tiles.per_line == 2 {
            let top = theme::spacing().space_xxs;
            under.extend(buttons.take().map(|buttons| {
                buttons
                    .apply(widget::container)
                    .padding([top, 0, 0, 0])
                    .into()
            }));
        }
        style::page_header_with(
            common::tool_icon(Section::Essentials.icon(), 44),
            tr("Control Center"),
            under,
            buttons,
        )
    }

    /// A theme's tile: what needs attention on its page or what runs there,
    /// else what it holds
    fn section_tile(&self, section: Section, alerts: &[Alert]) -> Element<'_, Message> {
        let mut icon = common::tool_icon(section.icon(), 44);
        let (offers, here): (Vec<&Alert>, Vec<&Alert>) = alerts
            .iter()
            .filter(|alert| section.tools().contains(&alert.tool))
            .partition(|alert| alert.offer);
        let running = section
            .tools()
            .iter()
            .find_map(|&tool| match self.tile(tool) {
                Summary::Working(caption) => Some(caption),
                _ => None,
            });
        let caption = match (here.as_slice(), running) {
            ([], None) => offers.first().map_or_else(
                || tr(caption_of(section)).to_owned(),
                |offer| offer.title.clone(),
            ),
            ([], Some(running)) => {
                icon = at_work(icon);
                running
            }
            ([alert], _) => alert.title.clone(),
            (several, _) => tools_menu::things(several.len()),
        };
        if !here.is_empty() {
            icon = style::warned(icon);
        }
        tile(
            icon,
            tr(section.title()),
            caption,
            !here.is_empty(),
            Message::Section(section),
        )
    }
}

/// "and 2 others": the alerts after the one that the header names
fn and_more(count: usize) -> String {
    fill(
        tr_n("and {} other", "and {} others", count as u64),
        &count.to_string(),
    )
}

/// A group of tiles under its title, and the next one `beside` it when both
/// fit on a line, their tiles in line with those of the other groups
fn group_view<'a>(
    group: (&'static str, Vec<Element<'a, Message>>),
    beside: Option<(&'static str, Vec<Element<'a, Message>>)>,
    per_line: usize,
) -> Element<'a, Message> {
    let column = |title, content| {
        widget::column::with_capacity(2)
            .spacing(theme::spacing().space_xxs)
            .push(text::heading(title))
            .push(content)
    };
    let (title, tiles) = group;
    let Some(beside) = beside else {
        return column(tr(title), style::tile_grid(tiles, per_line)).into();
    };
    // (over the first tile of each: a line kept over the others)
    let titled = [(title, tiles), beside]
        .into_iter()
        .flat_map(|(title, tiles)| {
            let titles = std::iter::once(tr(title)).chain(std::iter::repeat(" "));
            titles.zip(tiles)
        })
        .map(|(title, tile)| column(title, tile).width(Length::Fill).into())
        .collect();
    style::tile_grid(titled, per_line)
}

/// COSMIC Settings, the menu's last entry
fn settings_tile<'a>() -> Element<'a, Message> {
    tile(
        style::plain_disc(tools_menu::SETTINGS_ICON, 44),
        tr("Settings"),
        tr(SETTINGS_CAPTION).to_owned(),
        false,
        Message::Settings,
    )
}

/// What a theme's tile says when all is well (the trial session has neither
/// a name to give the computer nor a picture to choose)
fn caption_of(section: Section) -> &'static str {
    match section {
        Section::Computer if sterenn_apps::live::session() => tools_menu::LIVE_COMPUTER,
        Section::Look if sterenn_apps::live::session() => tools_menu::LIVE_LOOK,
        _ => section.caption(),
    }
}

/// A tool of The essentials, saying how things are
fn tool_tile<'a>(tool: Tool, summary: &Summary) -> Element<'a, Message> {
    let warns = matches!(summary, Summary::Warns(_));
    let icon = symbol_of(tool, 44, warns);
    let icon = match summary {
        Summary::Working(_) => at_work(icon),
        _ => icon,
    };
    tile(
        icon,
        tr(tool.title()),
        said(tool, summary),
        warns,
        Message::Open(Some(tool)),
    )
}

/// A symbol with the mark of a change under way on its corner
fn at_work<'a>(icon: Element<'a, Message>) -> Element<'a, Message> {
    style::marked(icon, style::mark(style::Mark::Working, false))
}

/// A large tile, a button: its symbol, its name, then one or two lines, in
/// the warning color when something needs attention
fn tile<'a>(
    icon: Element<'a, Message>,
    title: &'a str,
    caption: String,
    warns: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let caption = caption.trim_end_matches('.').to_owned();
    let line = if warns {
        style::caption(caption.clone())
    } else {
        dim_caption(caption.clone())
    };
    let line = line.wrapping(Wrapping::Word).into();
    widget::column::with_capacity(4)
        .push(icon)
        .push(widget::space::vertical().height(theme::spacing().space_xxs))
        .push(common::row_title(title).ellipsize(ONE_LINE))
        .push(if warns { warning(line) } else { line })
        .padding(PADDING)
        .width(Length::Fill)
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(style::tile_style(false))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(HEIGHT))
        .name(title)
        .description(caption)
        .on_press(on_press)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An entry of the menu left out of the groups would have no tile
    #[test]
    fn every_entry_has_its_tile() {
        for section in SECTIONS {
            let groups = GROUPS.iter().filter(|(_, tiles)| tiles.contains(&section));
            let expected = usize::from(section != Section::Essentials);
            assert_eq!(groups.count(), expected, "{section:?}");
        }
        assert!(GROUPS.iter().any(|(title, _)| *title == WITH_SETTINGS));
    }

    #[test]
    fn a_narrow_window_has_fewer_tiles_a_line() {
        assert_eq!(per_line(SIZE.0), 4);
        assert_eq!(per_line(1920.0), 4);
        assert_eq!(per_line(WIDTH + BORDERS), 4);
        assert_eq!(per_line(WIDTH + BORDERS - 1.0), 2);
        assert_eq!(per_line(520.0), 2);
    }
}
