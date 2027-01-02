// Control Center: the menu at the side of the window, a few themes named
// after what people want to do (tool_list.rs), and the page of each theme:
// a row for each of its tools, saying how things are, with the tool's own
// action when it has one (the row itself opens the tool's page). Install
// apps, Make it yours and Advanced are tools of their own: their entry
// opens the tool. The essentials, the page Tools opens on, also says what
// needs attention on the other pages, as the menu has no badges, and starts
// with a verdict: all is well, or how many things to look at.
// Devices ends with the pages of COSMIC Settings people look for there.
// Your computer starts with the computer's name.

use super::*;
use crate::i18n::tr_n;
use cosmic::widget::nav_bar;
use overview::{Alert, ONE_LINE, said, spinner, symbol_of, warning};

/// The width of every page, the menu's own pages and the tools'
pub(super) const PAGE_WIDTH: f32 = 640.0;

/// A row's height on a theme's page: two lines and a button
const ROW_HEIGHT: f32 = 56.0;

/// The room around a theme's rows, inside the list box
const LIST_PADDING: u16 = 6;

/// The pages of COSMIC Settings listed under Devices' own tools: what
/// people look for among their devices and Sterenn OS adds nothing to.
/// Each one's symbol, title, caption and name for cosmic-settings.
pub(super) const SETTINGS_PAGES: [(&str, &str, &str, &str); 4] = [
    (
        "video-display-symbolic",
        "Displays",
        "Resolution, scale, several screens",
        "displays",
    ),
    (
        "audio-volume-high-symbolic",
        "Sound",
        "Speakers, headphones, microphone",
        "sound",
    ),
    (
        "bluetooth-symbolic",
        "Bluetooth",
        "Headphones, speakers, controllers, mice",
        "bluetooth",
    ),
    (
        "input-keyboard-symbolic",
        "Mouse and keyboard",
        "Speed, touchpad, keyboard layout",
        "input",
    ),
];

/// The menu's pages' own texts
pub(super) const TEXTS: &[&str] = &[
    LIVE_COMPUTER,
    LIVE_APPS,
    LIVE_LOOK,
    "All is well: nothing to do for now.",
    "One thing needs your attention.",
    "{} thing needs your attention.",
    "{} things need your attention.",
    "Checking…",
    "In Settings",
    "Displays",
    "Resolution, scale, several screens",
    "Sound",
    "Speakers, headphones, microphone",
    "Bluetooth",
    "Headphones, speakers, controllers, mice",
    "Mouse and keyboard",
    "Speed, touchpad, keyboard layout",
];

/// The menu's last entry: COSMIC Settings, an app of its own (the page
/// shown stays)
#[derive(Clone, Copy)]
pub(super) struct SettingsEntry;

/// The menu: an entry for each theme, then apart Advanced and Settings.
/// Only the entries this account gets (a child's has no Advanced, the
/// trial session only what works before installing: tools_account.rs).
pub(super) fn menu() -> nav_bar::Model {
    let mut model = nav_bar::Model::default();
    let sections = SECTIONS
        .into_iter()
        .filter(|section| tools_account::section_offered(*section));
    let mut apart = false;
    for section in sections {
        apart = section == Section::Advanced;
        model
            .insert()
            .text(tr(section.title()))
            .icon(widget::icon::from_name(section.icon()).size(16).icon())
            .data(section)
            .divider_above(apart);
    }
    model
        .insert()
        .text(tr("Settings"))
        .icon(widget::icon::from_name(SETTINGS_ICON).size(16).icon())
        .data(SettingsEntry)
        .divider_above(!apart);
    model
}

/// The first lines that change in the trial session: Your computer's,
/// Install apps' and Make it yours'
pub(super) const LIVE_COMPUTER: &str = "What it is made of.";
pub(super) const LIVE_APPS: &str = "Apps you add now stay until the computer turns off.";
pub(super) const LIVE_LOOK: &str = "The wallpaper, the theme and the layout.";

/// COSMIC Settings' symbol, a gear (Advanced has a terminal)
pub(super) const SETTINGS_ICON: &str = "preferences-system-symbolic";

/// The tools with a row on a theme's page, in the menu's order
pub(super) fn rows() -> impl Iterator<Item = Tool> {
    SECTIONS
        .into_iter()
        .filter(|section| section.page().is_none())
        .flat_map(|section| section.tools().iter().copied())
}

impl App {
    /// The menu as libcosmic draws it (Application::nav_bar, app/mod.rs),
    /// where Space opens a page as Enter does
    pub(super) fn menu_bar(&self) -> Option<Element<'_, cosmic::Action<Message>>> {
        use cosmic::app::Action;
        if !self.core.nav_bar_active() {
            return None;
        }
        let menu = widget::segmented_button::vertical(&self.nav)
            .on_activate(|id| cosmic::Action::Cosmic(Action::NavBar(id)))
            .on_context(|id| cosmic::Action::Cosmic(Action::NavBarContext(id)))
            .window_id_maybe(self.core.main_window_id())
            .on_surface_action(|action| cosmic::Action::Surface(action.flatten()))
            .apply(sterenn_apps::style::side_menu)
            .width(Length::Shrink)
            .height(Length::Fill);
        let menu = if self.core.is_condensed() {
            menu
        } else {
            menu.max_width(280)
        };
        Some(sterenn_apps::space_key::like_enter(menu.into()))
    }

    /// The menu's entry of the page shown, highlighted
    pub(super) fn select_entry(&mut self) {
        let section = self.section;
        let entry = self
            .nav
            .iter()
            .find(|&id| self.nav.data::<Section>(id) == Some(&section));
        if let Some(id) = entry {
            self.nav.activate(id);
        }
    }

    /// What a tool's row says, a warning put aside ("Later") without the
    /// warning color until the week is over
    pub(super) fn row_summary(&self, tool: Tool) -> Summary {
        match self.tile(tool) {
            Summary::Warns(caption) if self.overview.is_aside(tool) => Summary::Says(caption),
            summary => summary,
        }
    }

    /// A theme's page: its header, what needs attention elsewhere (The
    /// essentials) or what runs (apps being installed), then a row for each
    /// of its tools that applies to this computer
    pub(super) fn section_page(&self, section: Section) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            ..
        } = theme::spacing();
        let tiles: Vec<(Tool, Summary)> = section
            .tools()
            .iter()
            .map(|&tool| (tool, self.row_summary(tool)))
            .filter(|(_, summary)| *summary != Summary::Hidden)
            .collect();
        // What needs attention on the other pages: The essentials says it
        // in a card, unless apps being installed have the card
        let working = matches!(self.tile(Tool::Apps), Summary::Working(_));
        let elsewhere = (section == Section::Essentials)
            .then(|| self.elsewhere())
            .flatten();
        let mut under = vec![if section == Section::Essentials {
            let shown = elsewhere.as_deref().filter(|_| !working);
            self.verdict(&tiles, elsewhere.is_some(), shown.map_or(0, warnings))
        } else {
            // (the trial session's computer has no name to change, nor
            // anything to move to another one)
            let lead = match section {
                Section::Computer if sterenn_apps::live::session() => LIVE_COMPUTER,
                _ => section.lead(),
            };
            dim_caption(tr(lead)).wrapping(Wrapping::Word).into()
        }];
        // The padlock's line, where a row shows one: Clean up, Install
        // OpenTabletDriver (common::admin_only)
        let padlock = tiles.iter().any(|(tool, _)| match tool {
            Tool::Space => !self.maintenance.cleaning(),
            Tool::Tablet => self.more.row_asks_admin(more::Part::Tablet),
            _ => false,
        });
        if padlock && let Some(line) = self.password_line() {
            under.push(line);
        }
        // One suggested button on the page: the card's, else the first
        // warning's action
        let warns = |(_, summary): &(Tool, Summary)| matches!(summary, Summary::Warns(_));
        let (card, card_asks) = match self.card(elsewhere.as_deref(), tiles.iter().any(warns)) {
            Some((card, asks)) => (Some(card), asks && !working),
            None => (None, false),
        };
        let first_warning = tiles
            .iter()
            .find(|row| warns(row))
            .map(|(tool, _)| *tool)
            .filter(|_| !card_asks);
        let header = crate::style::page_header_with(
            common::tool_icon(section.icon(), 44),
            tr(section.title()),
            under,
            None,
        );
        // (under the tiles, which replace the menu)
        let header = if self.tiles.shown() {
            let up = crate::style::up_link(tr("Control Center"), Some(tools_tiles::TO_TILES));
            crate::style::below_up_link(up, header)
        } else {
            header
        };
        let rows: Vec<Element<'_, Message>> = tiles
            .iter()
            .map(|(tool, summary)| self.row(*tool, summary, first_warning == Some(*tool)))
            .collect();
        let mut body = widget::column::with_capacity(9)
            .push(header)
            .push(widget::space::vertical().height(space_m));
        // The computer's name first, in a block of its own that never moves:
        // the card comes under it
        if section == Section::Computer && !sterenn_apps::live::session() {
            body = body
                .push(list_box(vec![self.name_block()]))
                .push(widget::space::vertical().height(space_s));
        }
        if let Some(card) = card {
            body = body
                .push(card)
                .push(widget::space::vertical().height(space_s));
        }
        let mut body = body.push(list_box(rows));
        if section == Section::Devices {
            let pages = SETTINGS_PAGES
                .into_iter()
                .filter(|(_, _, _, page)| *page != "bluetooth" || self.more.has_bluetooth())
                .map(|(icon, title, caption, page)| {
                    page_row(
                        crate::style::plain_disc(icon, 32),
                        tr(title),
                        dim_caption(tr(caption)).ellipsize(ONE_LINE).into(),
                        tr(caption),
                        None,
                        false,
                        Message::Overview(overview::Message::Settings(title, page)),
                    )
                })
                .collect();
            body = body
                .push(widget::space::vertical().height(space_m))
                .push(text::heading(tr("In Settings")))
                .push(widget::space::vertical().height(space_xxs))
                .push(list_box(pages));
        }
        frame(body.into(), None, PAGE_WIDTH)
    }

    /// The computer's name at the top of Your computer, shaped as a row:
    /// the name as its title, what it is under it, Rename…, which opens a
    /// dialog (more_name.rs). Not a button itself: nothing else to open.
    fn name_block(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xs, space_s, ..
        } = theme::spacing();
        widget::row::with_capacity(3)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(crate::style::plain_disc("tag-symbolic", 32))
            .push(
                widget::column::with_capacity(2)
                    .push(common::row_title(self.more.computer_name()).ellipsize(ONE_LINE))
                    .push(
                        dim_caption(tr("This computer’s name on the network and in Bluetooth."))
                            .ellipsize(ONE_LINE),
                    )
                    .width(Length::Fill),
            )
            .push(
                widget::button::standard(tr("Rename…"))
                    .on_press(Message::More(more::Message::Name(more::NameMessage::Open))),
            )
            .padding([0, space_xs])
            .height(Length::Fixed(ROW_HEIGHT))
            .into()
    }

    /// What needs attention on the pages other than The essentials
    fn elsewhere(&self) -> Option<Vec<Alert>> {
        self.alerts_of(|tool| !Section::Essentials.tools().contains(&tool))
    }

    /// What needs attention among some tools, the most urgent first,
    /// without what "Later" put aside. None until every row says something
    /// (so that nothing comes and goes as the window opens)
    pub(super) fn alerts_of(&self, among: impl Fn(Tool) -> bool) -> Option<Vec<Alert>> {
        let all: Vec<(Tool, Summary)> = rows().map(|tool| (tool, self.tile(tool))).collect();
        if all.iter().any(|(_, summary)| *summary == Summary::Pending) {
            return None;
        }
        let shown: Vec<(Tool, Summary)> =
            all.into_iter().filter(|(tool, _)| among(*tool)).collect();
        let mut alerts = self.alerts(&shown);
        alerts.retain(|alert| !self.overview.hides(alert));
        Some(alerts)
    }

    /// The essentials' first line: all is well, or how many things need
    /// attention, its own rows that warn and what the card says of the
    /// other pages (`elsewhere`). Until every row was `read` once, that it
    /// is being looked at.
    fn verdict(
        &self,
        tiles: &[(Tool, Summary)],
        read: bool,
        elsewhere: usize,
    ) -> Element<'_, Message> {
        let pending = tiles
            .iter()
            .any(|(_, summary)| *summary == Summary::Pending);
        let here = tiles
            .iter()
            .filter(|(_, summary)| matches!(summary, Summary::Warns(_)))
            .count();
        if pending || !read {
            return dim_caption(tr("Checking…")).into();
        }
        match here + elsewhere {
            0 => dim_caption(tr("All is well: nothing to do for now.")).into(),
            1 => warning(crate::style::caption(tr("One thing needs your attention.")).into()),
            count => warning(crate::style::caption(things(count)).into()),
        }
    }

    /// The card above the rows: apps being installed, wherever the person
    /// went meanwhile. On The essentials, else, the most urgent thing that
    /// needs attention on the other pages, or the one just put aside
    /// (whether it has the page's suggested button)
    fn card(
        &self,
        elsewhere: Option<&[Alert]>,
        warns: bool,
    ) -> Option<(Element<'_, Message>, bool)> {
        if let Summary::Working(caption) = self.tile(Tool::Apps) {
            let card = overview::working_card(Tool::Apps, caption).map(Message::Overview);
            return Some((card, false));
        }
        let suggested = elsewhere?
            .first()
            .is_some_and(|first| first.suggested(warns));
        let card = self.alert_card(elsewhere?, suggested, |tool| {
            !Section::Essentials.tools().contains(&tool)
        })?;
        Some((card, suggested))
    }

    /// The card of the most urgent of the `alerts` of some tools, else of
    /// the one just put aside `among` them
    pub(super) fn alert_card(
        &self,
        alerts: &[Alert],
        suggested: bool,
        among: impl Fn(Tool) -> bool,
    ) -> Option<Element<'_, Message>> {
        let narrow = self.tiles.narrow();
        let card = if alerts.is_empty() {
            let (held, said) = self.overview.held().filter(|(tool, _)| among(*tool))?;
            let alert = self.alerts(&[(held, self.tile(held))]).into_iter().next()?;
            overview::held_card(&alert, said, narrow)
        } else {
            self.overview.alert_view(alerts, suggested, narrow)?
        };
        Some(card.map(Message::Overview))
    }

    /// A tool's row: its round symbol, its title over what it says (in the
    /// warning color when it needs attention: the badge on the symbol says
    /// it without the color), its own action and "Later" on a warning, and
    /// the chevron of its page, or a spinner while it changes something
    fn row(&self, tool: Tool, summary: &Summary, suggested: bool) -> Element<'_, Message> {
        let title = tr(tool.title());
        let warns = matches!(summary, Summary::Warns(_));
        let said = said(tool, summary);
        let caption: Element<'_, Message> = match summary {
            Summary::Warns(_) => warning(
                crate::style::caption(said.clone())
                    .ellipsize(ONE_LINE)
                    .into(),
            ),
            // (a line kept, so that the title stays where it is)
            Summary::Pending => dim_caption(" ").into(),
            _ => dim_caption(said.clone()).ellipsize(ONE_LINE).into(),
        };
        let mut controls = widget::row::with_capacity(2)
            .spacing(theme::spacing().space_xxs)
            .align_y(Alignment::Center);
        if let Some(control) = self.row_control(tool, suggested) {
            controls = controls.push(control);
        }
        // (quiet: the row's action stays its one filled button)
        if warns {
            controls = controls.push(
                crate::style::quiet_button(tr("Later"))
                    .on_press(Message::Overview(overview::Message::Later(tool))),
            );
        }
        // (its command on hover, as on the tool's page)
        crate::tools_details::with_command(
            page_row(
                symbol_of(tool, 32, warns),
                title,
                caption,
                said,
                Some(controls.into()),
                matches!(summary, Summary::Working(_)),
                Message::Open(Some(tool)),
            ),
            self.row_command(tool),
        )
    }

    /// The command that does what the row's own action does, as
    /// row_control picks it
    fn row_command(&self, tool: Tool) -> Option<&'static str> {
        match tool {
            Tool::Update if self.devices_warn() => self.maintenance.firmware_command(),
            Tool::Update => self.updates.row_command(),
            Tool::Space => self.maintenance.clean_command(),
            _ => None,
        }
    }

    /// A tool's own action on its row, as on its page, in the accent color
    /// when suggested (None: the row only opens the page)
    fn row_control(&self, tool: Tool, suggested: bool) -> Option<Element<'_, Message>> {
        match tool {
            // A warning about the devices: their updates, not Check now
            // (which looks for a version of the system)
            Tool::Update if self.devices_warn() => self
                .maintenance
                .firmware_control(suggested)
                .map(|control| control.map(Message::Maintenance)),
            Tool::Update => self
                .updates
                .row_control(suggested)
                .map(|control| control.map(Message::Updates)),
            Tool::Backup => self
                .overview
                .backup_control(suggested)
                .map(|control| control.map(Message::Overview)),
            Tool::Space => self
                .maintenance
                .clean_control(suggested)
                .map(|control| control.map(Message::Maintenance)),
            Tool::Print | Tool::Tablet | Tool::Battery => self
                .more
                .row_control(more_part(tool), suggested)
                .map(|control| control.map(Message::More)),
            Tool::Help => Some(
                crate::style::web_button(tr("Open the guide"))
                    .on_press(Message::Overview(overview::Message::Docs))
                    .into(),
            ),
            // The children's requests, in Parental controls
            Tool::Parental if self.overview.requests() > 0 => {
                let button = if suggested {
                    widget::button::suggested(tr("Answer"))
                } else {
                    widget::button::standard(tr("Answer"))
                };
                Some(button.on_press(Message::Open(Some(Tool::Parental))).into())
            }
            _ => None,
        }
    }

    /// Whether Update's row warns about the devices' own updates
    /// (tools.rs, summary: nothing runs, no new version of the system)
    fn devices_warn(&self) -> bool {
        self.updates.working().is_none()
            && self.updates.found().is_none()
            && self
                .overview
                .devices_waiting(self.updates.system().as_ref())
                .is_some()
    }

    /// The search's results, in place of the page
    pub(super) fn results_page(&self) -> Element<'_, Message> {
        frame(
            self.overview.results().map(Message::Overview),
            None,
            PAGE_WIDTH,
        )
    }
}

/// How many alerts ask for something (an offer does not)
fn warnings(alerts: &[Alert]) -> usize {
    alerts.iter().filter(|alert| !alert.offer).count()
}

/// "3 things need your attention."
pub(super) fn things(count: usize) -> String {
    fill(
        tr_n(
            "{} thing needs your attention.",
            "{} things need your attention.",
            count as u64,
        ),
        &count.to_string(),
    )
}

/// A row of a theme's page: a round symbol, a title over one line that
/// says how things are (`said`: the same for screen readers), the row's
/// buttons, then the chevron of what it opens, or a spinner while a change
/// runs. The whole row is a button.
fn page_row<'a>(
    symbol: Element<'a, Message>,
    title: &'a str,
    caption: Element<'a, Message>,
    said: impl Into<std::borrow::Cow<'a, str>>,
    controls: Option<Element<'a, Message>>,
    working: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xs, space_s, ..
    } = theme::spacing();
    widget::row::with_capacity(4)
        .spacing(space_s)
        .align_y(Alignment::Center)
        .push(symbol)
        .push(
            widget::column::with_capacity(2)
                .push(common::row_title(title).ellipsize(ONE_LINE))
                .push(caption)
                .width(Length::Fill),
        )
        .push_maybe(controls)
        .push(if working {
            spinner()
        } else {
            common::symbol("go-next-symbolic", 16).into()
        })
        .padding([0, space_xs])
        .height(Length::Fill)
        .apply(widget::button::custom)
        .class(crate::style::list_row_style())
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fixed(ROW_HEIGHT))
        .name(title)
        .description(said)
        .on_press(on_press)
        .into()
}

/// Rows in COSMIC's list box, a line between two of them (from the title,
/// as far as the chevron's end)
fn list_box<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut list = widget::column::with_capacity(rows.len() * 2);
    for (n, row) in rows.into_iter().enumerate() {
        if n > 0 {
            list = list.push(
                widget::divider::horizontal::default()
                    .apply(widget::container)
                    .padding([0, 0, 0, 52]),
            );
        }
        list = list.push(row);
    }
    list.width(Length::Fill)
        .apply(widget::container)
        .padding(LIST_PADDING)
        .width(Length::Fill)
        .class(theme::Container::List)
        .into()
}

#[cfg(test)]
#[path = "tools_menu_tests.rs"]
mod tests;
