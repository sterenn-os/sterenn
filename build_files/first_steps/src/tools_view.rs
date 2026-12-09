// Control Center: a tool's page in the window (tools.rs). The way up to
// its theme's page (none for a tool the menu opens itself), its header
// (its symbol, its name, what it does, the "?" of its guide), its rows,
// which come from the pages that hold their state, and with technical
// details shown (tools_details.rs), the matching command.

use super::*;

impl App {
    /// Escape (once the dialog of what did not work is closed), Alt + Left
    /// and the mouse's back button: one step back. The question before a
    /// restart first; on a tool, what the tool has open (its question, its
    /// field, its list), then the page it is under; on a theme's page,
    /// Rename's dialog, else the search emptied.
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
            Some(Tool::Phone) if self.phone.back() => Back::Wait,
            Some(Tool::Backup) if self.backup.back() => Back::Wait,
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
            Back::Leave if self.tool == Some(Tool::Help) && self.help.ai.is_open() => {
                self.handle(Message::Help(help::Message::Ai(crate::ai::Message::Close)))
            }
            Back::Leave => match self.tool.map(|tool| (tool, up_to(tool))) {
                Some((_, Some(up))) => self.handle(up),
                _ => Task::none(),
            },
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
                if self.details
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

    /// A tool's page: the way back, its header, its rows, then its command
    pub(super) fn tool_page(&self, tool: Tool) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs, space_m, ..
        } = theme::spacing();
        let (mut title, mut lead, _) = tool.texts();
        let mut icon = tool.icon();
        // A kind of apps open in Install apps: its own title, one level
        // down from the tool
        let list = (tool == Tool::Apps)
            .then(|| self.more.open_list())
            .flatten();
        // The way up: a kind of apps to Install apps, the AI assistant to
        // Get help, a tool to the page it is under (none for a tool the
        // menu opens itself)
        let up = match list {
            Some(n) => {
                let category = &apps::CATEGORIES[n];
                (title, icon) = (category.title, category.icon);
                lead = apps::TICK_NOTE;
                Some(style::up_link(
                    tr(tool.texts().0),
                    Some(Message::More(more::Message::ListOpen(None))),
                ))
            }
            None if tool == Tool::Help && self.help.ai.is_open() => {
                (title, icon) = ("AI assistant", "chat-symbolic");
                lead = "It sees how this computer is doing and changes nothing. Its answers can be wrong.";
                Some(style::up_link(
                    tr(tool.texts().0),
                    Some(Message::Help(help::Message::Ai(crate::ai::Message::Close))),
                ))
            }
            // The backup's set-up and Get files back: forms, Cancel at
            // their foot
            None if tool == Tool::Backup && self.backup.heading().is_some() => {
                (title, lead) = self.backup.heading().unwrap_or((title, lead));
                None
            }
            None => up_to(tool).map(|up| {
                let parent = match &up {
                    Message::Open(Some(parent)) => parent.title(),
                    _ => Section::of(tool).title(),
                };
                style::up_link(tr(parent), Some(up))
            }),
        };
        // A child or a standard account: the controls that need root ask
        // for someone else's password, and carry a padlock
        // (common::admin_only), said under the purpose of the pages that
        // show such controls (Install apps: its lists of apps, not its
        // tiles)
        let asks_root = match tool {
            Tool::Apps => list.is_some(),
            _ => matches!(
                tool,
                Tool::Update
                    | Tool::Backup
                    | Tool::Space
                    | Tool::Tablet
                    | Tool::Inside
                    | Tool::Disks
                    | Tool::Nvidia
                    | Tool::Rollback
                    | Tool::Repair
                    | Tool::Advanced
            ),
        };
        let password = asks_root.then(|| self.password_line()).flatten();
        // (not on Get help itself: the page is the help, its first row
        // opens the guide)
        let help = (tool != Tool::Help).then(|| {
            widget::tooltip(
                widget::button::icon(common::symbol_handle("dialog-question-symbolic", 0))
                    .name(tr("Help on this tool"))
                    .on_press(Message::Docs(Some(tool))),
                text::body(tr("Help on this tool")),
                widget::tooltip::Position::Bottom,
            )
        });
        let mut under = vec![dim_caption(tr(lead)).wrapping(Wrapping::Word).into()];
        under.extend(password);
        // Your picture: the account's own picture at the top
        let picture = match self.picture.header_picture() {
            Some(handle) if tool == Tool::Picture => widget::image(handle)
                .width(Length::Fixed(44.0))
                .height(Length::Fixed(44.0))
                .into(),
            _ => common::tool_icon(icon, 44),
        };
        let header =
            crate::style::page_header_with(picture, tr(title), under, help.map(Element::from));
        // (until what it shows is read: its header only)
        let rows = if self.ready(tool) {
            self.tool_view(tool)
        } else {
            widget::space::vertical().height(Length::Shrink).into()
        };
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
        // The matching command, with technical details shown
        // (the AI assistant has no command: Get help's is not its own)
        if tool == Tool::Backup
            && let Some(foot) = self.backup.foot()
        {
            return frame(
                body.into(),
                Some(foot.map(Message::Backup)),
                tools_menu::PAGE_WIDTH,
            );
        }
        let footer = tool
            .command()
            .filter(|_| self.details && !(tool == Tool::Help && self.help.ai.is_open()))
            .map(|command| {
                widget::row::with_capacity(4)
                    .spacing(space_xxs)
                    .align_y(Alignment::Center)
                    .push(widget::space::horizontal().width(Length::Fill))
                    .push(dim_caption(tr("In a terminal:")))
                    .push(text::monotext(command).size(13))
                    .push(
                        widget::button::icon(common::symbol_handle("edit-copy-symbolic", 0))
                            .name(tr("Copy"))
                            .tooltip(tr("Copy"))
                            .on_press(Message::CopyCommand(command)),
                    )
                    .into()
            });
        frame(body.into(), footer, tools_menu::PAGE_WIDTH)
    }

    /// Whose password the padlock asks for, by name when one person is the
    /// administrator, said under the purpose of the pages whose controls
    /// carry one (common::admin_only); None for an administrator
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
/// that page (None: a tool the menu opens itself)
pub(super) fn up_to(tool: Tool) -> Option<Message> {
    let section = Section::of(tool);
    match section.page() {
        Some(page) if page == tool => None,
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
    widget::column::with_capacity(2)
        .push(
            // Nothing above the way up: the header lands where Parental
            // controls has it
            center(body)
                .padding([0, 0, space_xxs, 0])
                .apply(widget::scrollable)
                .id(cosmic::iced::widget::Id::new(page_keys::PAGE))
                .height(Length::Fill),
        )
        .push_maybe(footer.map(|footer| center(footer).padding([space_s, 0, 0, 0])))
        .padding([0, 0, space_s, 0])
        .into()
}
