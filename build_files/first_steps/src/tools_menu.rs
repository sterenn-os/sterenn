// Sterenn OS Tools: the menu at the side of the window, a few themes named
// after what people want to do (tool_list.rs), and the page of each theme:
// a row for each of its tools, saying how things are, with the tool's own
// action when it has one (the row itself opens the tool's page). Install
// apps, Make it yours and For experienced users are tools of their own:
// their entry opens the tool. Your computer, the page Tools opens on, also
// says what needs attention on the other pages, as the menu has no badges.

use super::*;
use cosmic::widget::nav_bar;
use overview::{ONE_LINE, said, spinner, symbol_of, warning};

/// The width of every page, the menu's own pages and the tools'
pub(super) const PAGE_WIDTH: f32 = 640.0;

/// A row's height on a theme's page: two lines and a button
const ROW_HEIGHT: f32 = 56.0;

/// The room around a theme's rows, inside the list box
const LIST_PADDING: u16 = 6;

/// The menu's last entry: COSMIC Settings, an app of its own (the page
/// shown stays)
#[derive(Clone, Copy)]
pub(super) struct SettingsEntry;

/// The menu: an entry for each theme, then apart For experienced users and
/// Settings
pub(super) fn menu() -> nav_bar::Model {
    let mut model = nav_bar::Model::default();
    for section in SECTIONS {
        model
            .insert()
            .text(tr(section.title()))
            .icon(widget::icon::from_name(section.icon()).size(16).icon())
            .data(section)
            .divider_above(section == Section::Advanced);
    }
    model
        .insert()
        .text(tr("Settings"))
        .icon(widget::icon::from_name(SETTINGS_ICON).size(16).icon())
        .data(SettingsEntry);
    model
}

/// COSMIC Settings' symbol, a gear (For experienced users has a terminal)
pub(super) const SETTINGS_ICON: &str = "preferences-system-symbolic";

/// The tools with a row on a theme's page, in the menu's order
pub(super) fn rows() -> impl Iterator<Item = Tool> {
    SECTIONS
        .into_iter()
        .filter(|section| section.page().is_none())
        .flat_map(|section| section.tools().iter().copied())
}

impl App {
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
    fn row_summary(&self, tool: Tool) -> Summary {
        match self.tile(tool) {
            Summary::Warns(caption) if self.overview.is_aside(tool) => Summary::Says(caption),
            summary => summary,
        }
    }

    /// A theme's page: its header, what needs attention elsewhere (Your
    /// computer) or what runs (apps being installed), then a row for each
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
        let parent = self.tile(Tool::Parental) != Summary::Hidden;
        let mut under = vec![
            dim_caption(tr(section.lead(parent)))
                .wrapping(Wrapping::Word)
                .into(),
        ];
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
        let card = self.card(section);
        let card_asks = card.is_some() && !matches!(self.tile(Tool::Apps), Summary::Working(_));
        let first_warning = tiles
            .iter()
            .find(|(_, summary)| matches!(summary, Summary::Warns(_)))
            .map(|(tool, _)| *tool)
            .filter(|_| !card_asks);
        let header = crate::style::page_header_with(
            common::tool_icon(section.icon(), 44),
            tr(section.title()),
            under,
            None,
        );
        let mut list = widget::column::with_capacity(tiles.len() * 2);
        for (n, (tool, summary)) in tiles.iter().enumerate() {
            if n > 0 {
                // (from the title, as far as the chevron's end)
                list = list.push(
                    widget::divider::horizontal::default()
                        .apply(widget::container)
                        .padding([0, 0, 0, 52]),
                );
            }
            list = list.push(self.row(*tool, summary, first_warning == Some(*tool)));
        }
        let list = list
            .width(Length::Fill)
            .apply(widget::container)
            .padding(LIST_PADDING)
            .width(Length::Fill)
            .class(theme::Container::List);
        let mut body = widget::column::with_capacity(5)
            .push(header)
            .push(widget::space::vertical().height(space_m));
        if let Some(card) = card {
            body = body
                .push(card)
                .push(widget::space::vertical().height(space_s));
        }
        let body = body.push(list);
        // First steps again, where help is
        let footer = (section == Section::Trouble).then(|| {
            widget::row::with_capacity(2)
                .spacing(space_xxs)
                .push(widget::space::horizontal().width(Length::Fill))
                .push(
                    widget::button::standard(tr("First steps again"))
                        .on_press(Message::Overview(overview::Message::Tour)),
                )
                .into()
        });
        frame(body.into(), footer, PAGE_WIDTH)
    }

    /// The card above the rows: apps being installed, wherever the person
    /// went meanwhile; on Your computer, else, what needs attention on the
    /// other pages, once every row says something (so that it does not come
    /// and go as the window opens)
    fn card(&self, section: Section) -> Option<Element<'_, Message>> {
        if let Summary::Working(caption) = self.tile(Tool::Apps) {
            return Some(overview::working_card(Tool::Apps, caption).map(Message::Overview));
        }
        if section != Section::Computer {
            return None;
        }
        let all: Vec<(Tool, Summary)> = rows().map(|tool| (tool, self.tile(tool))).collect();
        if all.iter().any(|(_, summary)| *summary == Summary::Pending) {
            return None;
        }
        let elsewhere: Vec<(Tool, Summary)> = all
            .into_iter()
            .filter(|(tool, _)| !section.tools().contains(tool))
            .collect();
        self.overview
            .alert_view(&self.alerts(&elsewhere))
            .map(|card| card.map(Message::Overview))
    }

    /// A tool's row: its round symbol, its title over what it says (in the
    /// warning color when it needs attention: the badge on the symbol says
    /// it without the color), its own action and "Later" on a warning, and
    /// the chevron of its page, or a spinner while it changes something
    fn row(&self, tool: Tool, summary: &Summary, suggested: bool) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_xs,
            space_s,
            ..
        } = theme::spacing();
        let title = tr(tool.title());
        let warns = matches!(summary, Summary::Warns(_));
        let said = said(tool, summary);
        let caption: Element<'_, Message> = match summary {
            Summary::Warns(_) => warning(text::caption(said.clone()).ellipsize(ONE_LINE).into()),
            // (a line kept, so that the title stays where it is)
            Summary::Pending => dim_caption(" ").into(),
            _ => dim_caption(said.clone()).ellipsize(ONE_LINE).into(),
        };
        let mut controls = widget::row::with_capacity(2)
            .spacing(space_xxs)
            .align_y(Alignment::Center);
        if let Some(control) = self.row_control(tool, suggested) {
            controls = controls.push(control);
        }
        if warns {
            controls = controls.push(
                widget::button::standard(tr("Later"))
                    .on_press(Message::Overview(overview::Message::Later(tool))),
            );
        }
        widget::row::with_capacity(4)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(symbol_of(tool, 32, warns))
            .push(
                widget::column::with_capacity(2)
                    .push(common::row_title(title).ellipsize(ONE_LINE))
                    .push(caption)
                    .width(Length::Fill),
            )
            .push(controls)
            .push(if matches!(summary, Summary::Working(_)) {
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
            .on_press(Message::Open(Some(tool)))
            .into()
    }

    /// A tool's own action on its row, as on its page, in the accent color
    /// when suggested (None: the row only opens the page)
    fn row_control(&self, tool: Tool, suggested: bool) -> Option<Element<'_, Message>> {
        match tool {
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
                widget::button::standard(tr("Open the guide"))
                    .on_press(Message::Overview(overview::Message::Docs))
                    .into(),
            ),
            _ => None,
        }
    }

    /// The search's results, in place of the page
    pub(super) fn results_page(&self) -> Element<'_, Message> {
        let body = widget::column::with_capacity(2)
            .push(widget::space::vertical().height(theme::spacing().space_s))
            .push(self.overview.results().map(Message::Overview));
        frame(body.into(), None, PAGE_WIDTH)
    }
}

#[cfg(test)]
#[path = "tools_menu_tests.rs"]
mod tests;
