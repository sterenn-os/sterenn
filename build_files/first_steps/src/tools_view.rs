// Control Center: a tool's page in the window (tools.rs), and the dialog
// over it. The way up to its theme's page (none for a tool the menu opens
// itself), its header (its symbol, its name, what it does, the "?" of its
// guide), and its rows, which come from the pages that hold their state.

use super::*;
use tools_tiles::TO_TILES;

/// A page that a tool opens in place of its own, one level down from it (a
/// kind of apps, the backup's set-up): its header, and what closes it
struct Opened {
    title: &'static str,
    icon: &'static str,
    lead: &'static str,
    /// None: not while something is under way
    close: Option<Message>,
}

impl App {
    /// What did not work, until it is answered, else a tool's own dialog
    /// (Web apps' question, the question before a change or a restart,
    /// Change computers taking a settings file back)
    pub(super) fn open_dialog(&self) -> Option<Element<'_, Message>> {
        if let Some(card) = self.cards.first() {
            return Some(card.dialog(Message::Card));
        }
        // (Web apps: the question before one is removed, Free up space:
        // the one before the trash is emptied)
        if self.tool == Some(Tool::WebApps)
            && let Some(dialog) = self.webapps.dialog()
        {
            return Some(dialog.map(Message::WebApps));
        }
        if self.tool == Some(Tool::Phone)
            && let Some(dialog) = self.phone.dialog()
        {
            return Some(dialog.map(Message::Phone));
        }
        if self.tool == Some(Tool::Backup)
            && let Some(dialog) = self.backup.dialog()
        {
            return Some(dialog.map(Message::Backup));
        }
        if self.tool == Some(Tool::Help)
            && let Some(dialog) = self.help.ai.dialog()
        {
            return Some(dialog.map(|message| Message::Help(help::Message::Ai(message))));
        }
        if self.tool == Some(Tool::Space)
            && let Some(dialog) = self.maintenance.dialog()
        {
            return Some(dialog.map(Message::Maintenance));
        }
        // (the question before a restart: Update, its row, Go back)
        if let Some(dialog) = self.updates.dialog() {
            return Some(dialog.map(Message::Updates));
        }
        self.more.dialog().map(|dialog| dialog.map(Message::More))
    }

    /// Escape (once the dialog of what did not work is closed), Alt + Left
    /// and the mouse's back button: one step back. The question before a
    /// restart first. On a tool, what the tool has open (its question, its
    /// field, its list), then the page it is under. On a theme's page,
    /// Rename's dialog, else the search emptied, else the tiles when they
    /// replace the menu.
    pub(super) fn back(&mut self) -> Task<Message> {
        if self.updates.asking_restart() {
            return self.handle(Message::Updates(updates_page::Message::CancelRestart));
        }
        let back = match self.tool {
            // (Rename's dialog, over Your computer)
            None if self.more.is_renaming() => self.more.back(None).map(Message::More),
            None => self.overview.back().map(Message::Overview),
            Some(Tool::WebApps) => self.webapps.back().map(Message::WebApps),
            Some(Tool::Space) => self.maintenance.back().map(Message::Maintenance),
            Some(Tool::Phone) => self.phone.back().map(Message::Phone),
            Some(Tool::Backup) => self.backup.back().map(Message::Backup),
            // (the other tools: only the questions of more.rs)
            Some(tool) => {
                let part = (tool == Tool::Apps).then_some(more::Part::Apps);
                self.more.back(part).map(Message::More)
            }
        };
        match back {
            Back::Page(message) => self.handle(message),
            Back::Wait => Task::none(),
            Back::Leave if self.tool == Some(Tool::Picture) => {
                self.handle(Message::Open(Some(Tool::Look)))
            }
            Back::Leave if self.tool == Some(Tool::Help) && self.help.ai.is_asking() => {
                self.handle(Message::Help(help::Message::Ai(crate::ai::Message::KeepIt)))
            }
            Back::Leave if self.tool == Some(Tool::Help) && self.help.ai.is_open() => {
                self.handle(Message::Help(help::Message::Ai(crate::ai::Message::Close)))
            }
            Back::Leave => {
                let up = match self.tool {
                    Some(tool) => up_to(tool, self.tiles.shown()),
                    // (a theme's page, under the tiles)
                    None if self.tiles.shown() && !self.on_tiles() => Some(TO_TILES),
                    None => None,
                };
                up.map_or_else(Task::none, |up| self.handle(up))
            }
        }
    }

    /// A tool's rows: the parts of the pages it shows
    pub(super) fn tool_view(&self, tool: Tool) -> Element<'_, Message> {
        let space_s = theme::spacing().space_s;
        let more = |part| self.more.view(part).map(Message::More);
        let parts: Vec<Element<'_, Message>> = match tool {
            Tool::Update => {
                let mut parts = vec![
                    self.updates
                        .view(updates_page::Part::Main)
                        .map(Message::Updates),
                ];
                if self.maintenance.has_firmware() {
                    parts.push(
                        self.maintenance
                            .view(maintenance::Part::Firmware)
                            .map(Message::Maintenance),
                    );
                }
                // (the update log is an administrator's to read: Get
                // help's details give everyone the version)
                if self.details
                    && system::is_admin()
                    && let Some(details) = self.updates.details_view()
                {
                    parts.push(details.map(Message::Updates));
                }
                parts
            }
            Tool::Space => vec![
                self.maintenance
                    .view(maintenance::Part::Space)
                    .map(Message::Maintenance),
            ],
            Tool::Backup => vec![self.backup.view().map(Message::Backup)],
            Tool::Rollback => vec![
                self.updates
                    .view(updates_page::Part::Rollback)
                    .map(Message::Updates),
            ],
            Tool::Repair => vec![
                self.maintenance
                    .view(maintenance::Part::Repair)
                    .map(Message::Maintenance),
                more(more::Part::Repair),
            ],
            Tool::Help => vec![
                self.help
                    .view(self.details && self.help.ai.allowed())
                    .map(Message::Help),
            ],
            Tool::WebApps => vec![self.webapps.view().map(Message::WebApps)],
            Tool::Apps => vec![
                self.more
                    .apps_page(&self.webapps.names())
                    .map(Message::More),
            ],
            Tool::Picture => vec![self.picture.view().map(Message::Picture)],
            Tool::Phone => vec![self.phone.view().map(Message::Phone)],
            Tool::RemoteHelp => vec![self.remote.view().map(Message::Remote)],
            Tool::Look => vec![
                self.more
                    .look_page(self.account.look_picture())
                    .map(Message::More),
            ],
            Tool::Advanced => vec![
                self.updates.advanced(self.details_row(), Message::Updates),
                more(more::Part::Advanced),
            ],
            _ => vec![more(more_part(tool))],
        };
        parts
            .into_iter()
            .fold(
                widget::column::with_capacity(3).spacing(space_s),
                |column, part| column.push(part),
            )
            .into()
    }

    /// What the tool has open in its page, if anything
    fn opened_in(&self, tool: Tool) -> Option<Opened> {
        match tool {
            Tool::Apps => self.more.open_list().map(|n| {
                let category = &apps::CATEGORIES[n];
                Opened {
                    title: category.title,
                    icon: category.icon,
                    lead: apps::TICK_NOTE,
                    close: Some(Message::More(more::Message::ListOpen(None))),
                }
            }),
            Tool::Help => self.help.ai.is_open().then_some(Opened {
                title: "AI assistant",
                icon: "chat-symbolic",
                lead: "It changes nothing. Its answers can be wrong.",
                close: Some(Message::Help(help::Message::Ai(crate::ai::Message::Close))),
            }),
            Tool::Backup => self.backup.heading().map(|(title, lead)| Opened {
                title,
                icon: tool.icon(),
                lead,
                close: (!self.backup.is_starting())
                    .then_some(Message::Backup(tools_backup::Message::Cancel)),
            }),
            Tool::Phone => self.phone.heading().map(|(title, lead)| Opened {
                title,
                icon: tool.icon(),
                lead,
                close: Some(Message::Phone(tools_phone::Message::CloseSetup)),
            }),
            _ => None,
        }
    }

    /// A tool's page: the way back, its header, then its rows
    pub(super) fn tool_page(&self, tool: Tool) -> Element<'_, Message> {
        let space_m = theme::spacing().space_m;
        let (mut title, mut lead, _) = tool.texts();
        let mut icon = tool.icon();
        // The trial session: what it adds stays until the computer turns
        // off, and it has no picture to choose
        if sterenn_apps::live::session() {
            lead = match tool {
                Tool::Apps => tools_menu::LIVE_APPS,
                Tool::Look => tools_menu::LIVE_LOOK,
                _ => lead,
            };
        }
        // The way up: from what the tool has open to the tool, from the tool
        // to the page it is under (none for a tool the menu opens itself,
        // while the menu is there)
        let up = match self.opened_in(tool) {
            Some(opened) => {
                (title, icon, lead) = (opened.title, opened.icon, opened.lead);
                Some(style::up_link(tr(tool.texts().0), opened.close))
            }
            None => up_to(tool, self.tiles.shown()).map(|up| {
                let parent = match &up {
                    Message::Open(Some(parent)) => parent.title(),
                    Message::Section(Section::Essentials) if self.tiles.shown() => "Control Center",
                    _ => Section::of(tool).title(),
                };
                style::up_link(tr(parent), Some(up))
            }),
        };
        // (until what it shows is read: its header only)
        common::padlock_drawn();
        let rows = if self.ready(tool) {
            self.tool_view(tool)
        } else {
            widget::space::vertical().height(Length::Shrink).into()
        };
        let foot = (tool == Tool::Backup)
            .then(|| self.backup.foot())
            .flatten()
            .map(|foot| foot.map(Message::Backup));
        // A child or a standard account: the controls that need root ask
        // for someone else's password, and carry a padlock
        // (common::admin_only), said under the purpose of the pages that
        // show one
        let password = common::padlock_drawn()
            .then(|| self.password_line())
            .flatten();
        // (not on Get help itself: the page is the help, its first row
        // opens the guide)
        let help = (tool != Tool::Help).then(|| {
            sterenn_apps::tip::under(
                widget::button::icon(common::symbol_handle("dialog-question-symbolic", 0))
                    .name(tr("Help on this tool"))
                    .on_press(Message::Docs(Some(tool))),
                tr("Help on this tool"),
            )
        });
        let mut under = vec![dim_caption(tr(lead)).wrapping(Wrapping::Word).into()];
        under.extend(password);
        // Your picture: the account's own picture at the top
        let picture = match self.picture.header_picture() {
            Some(handle) if tool == Tool::Picture => widget::image(handle)
                .width(Length::Fixed(64.0))
                .height(Length::Fixed(64.0))
                .into(),
            _ => common::tool_icon(icon, 44),
        };
        let header = crate::style::page_header_with(picture, tr(title), under, help);
        // (nothing under the rows: the footer's own margin keeps them apart
        // from it, and a page that fits in the window never scrolls for
        // an empty space)
        let body = widget::column::with_capacity(4)
            .push(match up {
                Some(up) => crate::style::below_up_link(up, header),
                None => header,
            })
            .push(widget::space::vertical().height(space_m))
            .push(rows);
        frame(body.into(), foot, tools_menu::PAGE_WIDTH)
    }

    /// Whose password the padlock asks for, by name when one person is the
    /// administrator, said under the purpose of the pages whose controls
    /// carry one (common::admin_only). None for an administrator
    pub(super) fn password_line(&self) -> Option<Element<'_, Message>> {
        if system::is_admin() {
            return None;
        }
        let text = match system::admin_names() {
            [name] => fill(tr("A padlock marks what asks for {}’s password."), name),
            _ => tr("A padlock marks what asks for the password of a parent or an administrator.")
                .to_owned(),
        };
        Some(
            widget::row::with_capacity(2)
                .spacing(theme::spacing().space_xxs)
                .align_y(Alignment::Center)
                .push(common::symbol("changes-prevent-symbolic", 14))
                .push(dim_caption(text).wrapping(Wrapping::Word))
                .into(),
        )
    }
}

/// Where a tool's way up goes: Web apps and Microsoft fonts to Install
/// apps, Your picture to Make it yours, a tool listed on a theme's page to
/// that page, a tool the menu opens itself to the tiles that replace the
/// menu (None: the menu is there)
pub(super) fn up_to(tool: Tool, tiles: bool) -> Option<Message> {
    let section = Section::of(tool);
    match section.page() {
        Some(page) if page == tool => tiles.then_some(TO_TILES),
        Some(page) => Some(Message::Open(Some(page))),
        None => Some(Message::Section(section)),
    }
}

/// A page: its content, which scrolls only when the window is made smaller
/// than its default size, and its footer, if any, always at the bottom
pub(super) fn frame<'a>(
    body: Element<'a, Message>,
    footer: Option<Element<'a, Message>>,
    width: f32,
) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xxs, space_s, ..
    } = theme::spacing();
    let center = |element: Element<'a, Message>| {
        element
            .apply(widget::container)
            .max_width(width)
            .apply(widget::container)
            .center_x(Length::Fill)
    };
    // Room above the page, or the header bar's search field would touch
    // its title. The room is taken from under the page: its last row may
    // come down to the foot of the menu, while a footer's buttons keep
    // their margin.
    let bottom = if footer.is_some() { space_s } else { 0 };
    widget::column::with_capacity(2)
        .push(
            center(body)
                .padding([space_s, 0, space_xxs, 0])
                .apply(widget::scrollable)
                .id(cosmic::iced::widget::Id::new(page_keys::PAGE))
                .height(Length::Fill),
        )
        .push_maybe(footer.map(|footer| center(footer).padding([space_s, 0, 0, 0])))
        .padding([0, 0, bottom, 0])
        .into()
}
