// The first steps tour: what its pages show (the body of each page and
// the widgets it is made of). The window around a page is tour_frame.rs,
// the apps lists tour_apps.rs, the small windows tour_windows.rs.

use super::*;
use crate::i18n::tr_n;

pub(super) fn accessibility_row<'a>(space_s: u16) -> Element<'a, Message> {
    // Accessibility, from the first page: what COSMIC's first-run assistant
    // (skipped, see build_files/20-cosmic.sh) offered
    settings::item_row(vec![
        row_disc("preferences-desktop-accessibility-symbolic"),
        two_lines(text::heading(tr("Accessibility")).into(), tr(ACCESSIBILITY)),
        action_button(
            "Settings",
            "Accessibility",
            &Action::Launch(&["cosmic-settings", "accessibility"]),
        ),
    ])
    .spacing(space_s)
    .into()
}

/// The width of what starts a row: a symbol, or its disc, sits in its
/// middle, so that the texts of all rows start at the same place
const ROW_START: u16 = 40;

/// A row's symbolic icon
pub(super) fn row_icon<'a>(name: &'static str) -> Element<'a, Message> {
    widget::icon::from_name(name)
        .size(20)
        .apply(widget::container)
        .center_x(ROW_START)
        .into()
}

/// A state symbol in front of a row: done (the green tick of all apps,
/// style::done_icon) or to look at
pub(super) fn state_icon<'a>(done: bool) -> Element<'a, Message> {
    if !done {
        // To do: a small dimmed dot, as in a list, which the check mark
        // replaces (an empty circle would read as a choice to click)
        let dot = widget::container(widget::space::horizontal().width(Length::Fixed(0.0)))
            .width(8)
            .height(8)
            .class(theme::Container::custom(|theme| {
                let mut color = theme.cosmic().on_bg_color();
                color.alpha = 0.5;
                cosmic::iced::widget::container::Style {
                    background: Some(cosmic::iced::Background::Color(color.into())),
                    border: cosmic::iced::Border {
                        radius: 4.0.into(),
                        ..Default::default()
                    },
                    ..Default::default()
                }
            }));
        return widget::container(dot)
            .center_x(ROW_START)
            .center_y(20)
            .into();
    }
    widget::container(style::done_icon(20))
        .center_x(ROW_START)
        .into()
}

/// A hardware check's symbol: the green tick (all right), or information,
/// warning or error symbols in the theme's colors
pub(super) fn status_icon<'a>(status: readiness::Status) -> Element<'a, Message> {
    use readiness::Status;
    let name = match status {
        Status::Good => return state_icon(true),
        Status::Info => "dialog-information-symbolic",
        Status::Warn => "dialog-warning-symbolic",
        Status::Bad => "dialog-error-symbolic",
    };
    widget::icon::from_name(name)
        .size(20)
        .apply(widget::container)
        .center_x(ROW_START)
        .class(theme::Container::custom(move |theme| {
            let cosmic = theme.cosmic();
            let color = match status {
                Status::Warn => cosmic.warning_color(),
                Status::Bad => cosmic.destructive_color(),
                _ => cosmic.on_bg_color(),
            };
            cosmic::iced::widget::container::Style {
                icon_color: Some(color.into()),
                ..Default::default()
            }
        }))
        .into()
}

/// The command that plays a short test sound, when the session has one
pub(super) fn test_sound() -> Option<&'static [&'static str]> {
    const SOUNDS: [&[&str]; 2] = [
        &[
            "pw-play",
            "/usr/share/sounds/freedesktop/stereo/audio-test-signal.oga",
        ],
        &["pw-play", "/usr/share/sounds/freedesktop/stereo/bell.oga"],
    ];
    SOUNDS
        .into_iter()
        .find(|command| in_path(command[0]) && Path::new(command[1]).is_file())
}

/// The live tour's highlights: cards in two columns, each with its color
/// icon, title and caption. They only show (no button, no arrow), all the
/// same height so that the columns line up.
pub(super) fn highlights_view<'a>(highlights: &'a [Highlight]) -> Element<'a, Message> {
    let cosmic_theme::Spacing {
        space_xs, space_s, ..
    } = theme::spacing();
    let cards = highlights
        .iter()
        .map(|highlight| {
            widget::row::with_capacity(2)
                .spacing(space_s)
                .align_y(Alignment::Center)
                .push(widget::icon::from_name(highlight.icon).size(32))
                .push(
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(tr(highlight.title)))
                        .push(with_keys(tr(highlight.caption)))
                        .width(Length::Fill),
                )
                .apply(widget::container)
                .padding([space_xs, space_s])
                .center_y(Length::Fixed(HIGHLIGHT_HEIGHT))
                .width(Length::Fill)
                .class(theme::Container::List)
                .into()
        })
        .collect();
    apps::grid(cards)
}

/// A highlight card's height: its title and two lines of caption (or one
/// line of keys and one of words), in every language
const HIGHLIGHT_HEIGHT: f32 = 80.0;

pub(super) fn heading<'a>(label: &'static str) -> Element<'a, Message> {
    text::heading(tr(label)).width(Length::Fill).into()
}

impl<T: Tour> App<T> {
    pub(super) fn body<'a>(&'a self, body: &'a Body, space_s: u16) -> Element<'a, Message> {
        let rows: Vec<Element<'a, Message>> = match body {
            Body::Welcome => {
                let illustration: Element<'a, Message> = match &self.welcome {
                    // HERO is 600 x 220 (the logo is square: it keeps its ratio)
                    Some(handle) => widget::svg(handle.clone()).width(600).height(220).into(),
                    None => widget::icon::from_name("computer-symbolic")
                        .size(128)
                        .into(),
                };
                return widget::column::with_capacity(2)
                    .spacing(theme::spacing().space_m)
                    .push(
                        widget::container(illustration)
                            .padding([space_s, 0])
                            .center_x(Length::Fill),
                    )
                    .push(settings::section().add(accessibility_row(space_s)))
                    .into();
            }
            Body::Origin => return self.origin_view(space_s),
            Body::Look => return self.look_view(space_s),
            Body::Desktop => return self.desktop_view(space_s),
            Body::Profiles => {
                let body = match self.sub {
                    Some(n) => self.category_list(n),
                    None => {
                        let tiles = (0..CATEGORIES.len()).map(|n| self.tile(n)).collect();
                        // The web apps open in Control Center
                        let web_apps = in_path(TOOLS).then_some(Message::Run(
                            apps::WEB_APPS_TITLE,
                            Action::Launch(WEB_APPS),
                        ));
                        vec![apps::grid(apps::with_web_apps(
                            tiles,
                            &self.web_apps,
                            web_apps,
                        ))]
                    }
                };
                return widget::column::with_children(body).spacing(space_s).into();
            }
            Body::Essentials(rows) => {
                let body = match self.sub {
                    Some(n) => self.category_list(n),
                    None => {
                        let rows: Vec<Element<'a, Message>> =
                            rows.iter().map(|row| row_view(row, space_s)).collect();
                        let tiles = vec![self.tile(apps::PASSWORDS), self.tile(DEVELOPMENT)];
                        vec![section(rows), apps::grid(tiles)]
                    }
                };
                return widget::column::with_children(body).spacing(space_s).into();
            }
            Body::Try => Try::ON_PAGE
                .iter()
                .map(|thing| {
                    let (title, caption) = thing.texts();
                    let label = match thing {
                        Try::Tiling if self.tiling => "Turn off",
                        Try::Tiling => "Turn on",
                        _ => "Try",
                    };
                    let available = thing.program().is_none_or(in_path);
                    let button = widget::button::standard(tr(label))
                        .on_press_maybe(available.then_some(Message::Try(*thing)));
                    // Its symbol on a disc, as the rows of the first page,
                    // and the green tick on its corner once tried
                    let start = if self.tried.contains(thing) {
                        done_disc(thing.symbol())
                    } else {
                        row_disc(thing.symbol())
                    };
                    settings::item_row(vec![
                        start,
                        two_lines(text::heading(tr(title)).into(), tr(caption)),
                        button.into(),
                    ])
                    .spacing(space_s)
                    .into()
                })
                .collect(),
            Body::Ready => return self.ready_view(space_s),
            Body::Readiness => return self.readiness_view(space_s),
            Body::Install => return self.install_view(space_s),
            Body::Highlights(highlights) => return highlights_view(highlights),
            Body::ChildLook => return self.child_look_view(space_s),
            Body::ChildRules => return self.child_rules_view(space_s),
            Body::ChildApps => return self.child_apps_view(space_s),
            Body::Rows(rows) => rows.iter().map(|row| self.row(row, space_s)).collect(),
        };
        section(rows)
    }

    /// A row; the tiling one says whether tiling is on
    fn row<'a>(&'a self, row: &'a Row, space_s: u16) -> Element<'a, Message> {
        match &row.button {
            Some((_, action @ Action::Try(Try::Tiling))) => settings::item_row(vec![
                two_lines(title_line(tr(row.title)), tr(row.caption)),
                action_button(
                    if self.tiling { "Turn off" } else { "Turn on" },
                    row.title,
                    action,
                ),
            ])
            .spacing(space_s)
            .into(),
            _ => row_view(row, space_s),
        }
    }

    pub(super) fn origin_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        // Four cards: room for a caption on three lines
        let cards = Origin::ALL.iter().fold(
            widget::row::with_capacity(4).spacing(space_s).height(148),
            |row, origin| {
                let (icon, name, caption) = origin.card();
                // (names of operating systems are not translated: "Windows"
                // is also a word of the catalog)
                let name = if *origin == Origin::Phone {
                    tr(name)
                } else {
                    name
                };
                let card = widget::column::with_capacity(3)
                    .spacing(4)
                    .align_x(Alignment::Center)
                    .push(widget::icon::from_name(icon).size(32))
                    .push(text::heading(name))
                    .push(
                        style::caption(tr(caption))
                            .align_x(Alignment::Center)
                            .wrapping(Wrapping::Word),
                    )
                    .width(Length::Fill)
                    .padding(space_s);
                row.push(
                    widget::button::custom(card)
                        .class(card_style(self.origin == Some(*origin)))
                        .height(Length::Fill)
                        .width(Length::Fill)
                        .name(style::chosen_name(name, self.origin == Some(*origin)))
                        .description(tr(caption))
                        .on_press(Message::Origin(*origin)),
                )
            },
        );
        // Those who come from Linux: new to it, or the short tour
        let level = (self.origin == Some(Origin::Linux)).then(|| {
            let buttons = style::choice(
                [tr("I am new to it"), tr("I know it well")],
                self.experienced,
                Message::Level,
            );
            settings::section().add(
                settings::item_row(vec![
                    two_lines(
                        text::heading(tr("Linux and you")).into(),
                        tr("I know it well: a shorter tour, in three steps."),
                    ),
                    buttons,
                ])
                .spacing(space_s),
            )
        });
        // Display: Normal or Large, everything bigger at once
        // (display_size.rs); on screens too small for it, the scale in
        // Settings (the screen's symbol, as in Control Center)
        let scale = match self.display {
            Some(large) => settings::item_row(vec![
                row_disc("video-display-symbolic"),
                two_lines(
                    text::heading(tr("Display")).into(),
                    tr("Large: the text, the pointer and the windows get bigger at once."),
                ),
                style::choice([tr("Normal"), tr("Large")], large, Message::Display),
            ]),
            None => settings::item_row(vec![
                row_disc("video-display-symbolic"),
                two_lines(
                    text::heading(tr("Screen scale")).into(),
                    tr("Text and windows too small or too big? Change the scale of the screen."),
                ),
                action_button(
                    "Display settings",
                    "Display settings",
                    &Action::Launch(&["cosmic-settings", "displays"]),
                ),
            ]),
        }
        .spacing(space_s);
        // (The progress of the first-boot apps is in the bottom bar: see
        // App::footer_progress)
        widget::column::with_capacity(3)
            .spacing(theme::spacing().space_m)
            .push(cards)
            .push_maybe(level)
            .push(
                settings::section()
                    .add(scale)
                    .add(accessibility_row(space_s)),
            )
            .into()
    }

    pub(super) fn look_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let theme_buttons = style::choice([tr("Dark"), tr("Light")], !self.dark, |light| {
            Message::Dark(!light)
        });
        // Panel and dock (Sterenn OS's own) or one bar at the bottom, drawn
        // small: cards the size of the wallpapers below
        let dock = settings::item_row(vec![
            two_lines(
                text::heading(tr("Layout")).into(),
                tr("Panel and dock: like the Mac. One bar at the bottom: like Windows."),
            ),
            style::layout_cards(self.bottom_bar, Message::Layout, style::LAYOUT_CARD),
        ])
        .spacing(space_s);
        let mut column = widget::column::with_capacity(5).spacing(space_s).push(
            settings::section()
                .add(settings::item_row(vec![
                    style::row_title(tr("Theme")).width(Length::Fill).into(),
                    theme_buttons,
                ]))
                .add(dock),
        );
        if !self.wallpapers.is_empty() {
            column = column
                .push(heading("Wallpaper"))
                .push(self.wallpaper_grid(space_s, "Wallpaper"));
        }
        if !self.avatars.is_empty() {
            let faces: Vec<(Element<'a, Message>, _)> = self
                .avatars
                .iter()
                .enumerate()
                .map(|(i, avatar)| {
                    let button = style::picture_button(
                        avatar.small.clone(),
                        style::PICTURE,
                        self.avatar == Some(i),
                        format!(
                            "{}: {}",
                            tr("Your picture"),
                            style::image_name(&avatar.path)
                        ),
                        Message::Avatar(i),
                    );
                    (button, avatar.big.clone())
                })
                .collect();
            // Two rows of 11, as wide as the 6 wallpapers above, within
            // 4 px (6 x 92 + 5 gaps of 16 = 632, 11 x 48 + 10 gaps of 10 =
            // 628)
            column = column
                .push(heading("Your picture"))
                .push(style::picture_rows(faces, 10));
        }
        column.into()
    }

    /// The wallpapers: the release's own (system::wallpapers() puts it
    /// first) in the place of four thumbnails, two by two, and the others
    /// four by row beside it. With eight others, a full block as wide as six
    /// thumbnails by row, whatever the number of releases (the earlier
    /// releases' wallpapers stay in COSMIC Settings). `label`: what screen
    /// readers say before each one's name.
    pub(super) fn wallpaper_grid<'a>(
        &'a self,
        space_s: u16,
        label: &'static str,
    ) -> Element<'a, Message> {
        const W: u16 = 92;
        const H: u16 = 52;
        const PER_ROW: usize = 4;
        let thumb = |i: usize, path: &'a Path, handle: &widget::image::Handle, w: u16, h: u16| {
            // The thumbnail fills its box, cropped like the desktop does
            let image = widget::image(handle.clone())
                .content_fit(cosmic::iced::ContentFit::Cover)
                .border_radius([9.0; 4])
                .width(w)
                .height(h);
            // The keyboard's focus shows on the chosen one too (card_style)
            widget::button::custom_image_button(image, None)
                .padding(0)
                .class(style::card_style(self.wallpaper.as_deref() == Some(path)))
                // For screen readers: "Wallpaper: comet", and whether it is
                // the current one
                .name(style::chosen_name(
                    format!("{}: {}", tr(label), style::image_name(path)),
                    self.wallpaper.as_deref() == Some(path),
                ))
                .selected(self.wallpaper.as_deref() == Some(path))
                .on_press(Message::Wallpaper(i))
        };
        let mut wallpapers = self.wallpapers.iter().enumerate().peekable();
        let release = wallpapers
            .next_if(|(_, (path, _))| system::release_wallpaper(path))
            .map(|(i, (path, handle))| thumb(i, path, handle, 2 * W + space_s, 2 * H + space_s));
        let mut rows = widget::column::with_capacity(3).spacing(space_s);
        let mut row = widget::row::with_capacity(PER_ROW).spacing(space_s);
        let mut in_row = 0;
        for (i, (path, handle)) in wallpapers {
            row = row.push(thumb(i, path, handle, W, H));
            in_row += 1;
            if in_row == PER_ROW {
                rows = rows.push(row);
                row = widget::row::with_capacity(PER_ROW).spacing(space_s);
                in_row = 0;
            }
        }
        if in_row > 0 {
            rows = rows.push(row);
        }
        widget::row::with_capacity(2)
            .spacing(space_s)
            .push_maybe(release)
            .push(rows)
            .into()
    }

    /// What this computer needs, found by system::computer(): only what
    /// asks for an action (Control Center has the rest). Each with its short
    /// name, which the last page lists when there are several.
    pub(super) fn computer_rows<'a>(
        &'a self,
        space_s: u16,
    ) -> Vec<(&'static str, Element<'a, Message>)> {
        let Some(computer) = &self.computer else {
            return Vec::new();
        };
        // Something to do: its symbol on a disc, as Control Center shows it
        // (with the green tick once done)
        let item = |symbol: &'static str,
                    done: bool,
                    title: String,
                    caption: String,
                    end: Option<Element<'a, Message>>| {
            let mut text_column = widget::column::with_capacity(2)
                .spacing(2)
                .push(text::heading(title))
                .width(Length::Fill);
            if !caption.is_empty() {
                text_column = text_column.push(dim_caption(caption).wrapping(Wrapping::Word));
            }
            let start = if done {
                done_disc(symbol)
            } else {
                row_disc(symbol)
            };
            let mut items = vec![start, text_column.into()];
            items.extend(end);
            Element::from(settings::item_row(items).spacing(space_s))
        };
        let mut rows = Vec::new();
        if computer.online == Some(false) {
            rows.push((
                "Internet connection",
                item(
                    "network-offline-symbolic",
                    false,
                    tr("No internet connection").to_owned(),
                    tr("Apps and updates need it.").to_owned(),
                    Some(action_button(
                        "Network settings",
                        "Network settings",
                        &Action::Launch(&["cosmic-settings", "network"]),
                    )),
                ),
            ));
        }
        match (computer.nvidia, &self.nvidia) {
            (Some(false), Nvidia::Switched) => {
                let mut caption = tr("The NVIDIA edition starts at the next restart.").to_owned();
                if computer.secure_boot {
                    caption.push(' ');
                    caption.push_str(tr("At the restart, a blue screen asks to enroll a key: choose Enroll MOK, Continue, Yes, then type the password sterennos (the keyboard is QWERTY there)."));
                }
                rows.push((
                    "NVIDIA graphics card",
                    item(
                        "pci-card-symbolic",
                        true,
                        tr("NVIDIA graphics card").to_owned(),
                        caption,
                        None,
                    ),
                ));
            }
            (Some(false), state) => {
                let switching = *state == Nvidia::Switching;
                rows.push((
                    "NVIDIA graphics card",
                    item(
                        "pci-card-symbolic",
                        false,
                        tr("NVIDIA graphics card").to_owned(),
                        tr(if switching {
                            "Downloading the NVIDIA edition… This can take a while."
                        } else {
                            "The NVIDIA edition has its driver: about 4 GB to download, active from the next restart."
                        })
                        .to_owned(),
                        // (Get started is the page's suggested button)
                        Some(
                            widget::button::standard(tr("Switch"))
                                .on_press_maybe(
                                    (!switching && Path::new(system::UPDATES_HELPER).exists())
                                        .then_some(Message::SwitchNvidia),
                                )
                                .into(),
                        ),
                    ),
                ));
            }
            _ => {}
        }
        if let Some(devices) = &computer.firmware
            && !devices.is_empty()
        {
            rows.push((
                "Firmware",
                item(
                    "application-x-firmware-symbolic",
                    false,
                    tr("Firmware updates are available").to_owned(),
                    devices.join(", "),
                    Some(action_button(
                        "Open Firmware",
                        "Open Firmware",
                        &Action::Launch(FIRMWARE),
                    )),
                ),
            ));
        }
        if let Some(on) = computer.battery_limit {
            rows.push((
                "Battery",
                style::switch_row(
                    settings::item_row(vec![
                        row_disc("battery-level-80-symbolic"),
                        two_lines(
                            text::heading(tr("Take care of the battery")).into(),
                            tr("Stop charging at 80% when the laptop stays plugged in: the battery lasts longer."),
                        ),
                        widget::toggler(on).on_toggle(Message::Battery).into(),
                    ])
                    .spacing(space_s),
                    tr("Take care of the battery"),
                    Some(Message::Battery(!on)),
                ),
            ));
        }
        rows
    }

    /// Live session: what the hardware checks found (readiness.rs)
    pub(super) fn readiness_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let Some(checks) = &self.readiness else {
            return settings::section()
                .add(
                    settings::item_row(vec![
                        widget::progress_bar::indeterminate_circular()
                            .size(20.0)
                            .into(),
                        text::body(tr("Checking this computer…")).into(),
                    ])
                    .spacing(space_s),
                )
                .into();
        };
        let rows = checks
            .iter()
            .map(|check| {
                let mut items = vec![
                    status_icon(check.status),
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(tr(check.title)))
                        .push(dim_caption(check.caption.as_str()).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                ];
                match check.help {
                    Some(readiness::Help::TestSound) => {
                        if let Some(sound) = test_sound() {
                            items.push(
                                widget::button::standard(tr("Test the sound"))
                                    .on_press(Message::Run("Test the sound", Action::Launch(sound)))
                                    .into(),
                            );
                        }
                    }
                    Some(readiness::Help::Disk) => items.push(
                        widget::button::standard(tr("How to do it"))
                            .trailing_icon(widget::button::link::icon())
                            .on_press(Message::Run(
                                check.title,
                                Action::OpenUri(install_url("disk")),
                            ))
                            .into(),
                    ),
                    None => {}
                }
                settings::item_row(items).spacing(space_s).into()
            })
            .collect();
        let footer = widget::row::with_capacity(2)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(
                dim_caption(tr(
                    "A printer or a game controller: plug it in to check it.",
                ))
                .wrapping(Wrapping::Word)
                .width(Length::Fill),
            )
            .push(widget::button::standard(tr("Copy the report")).on_press(Message::CopyReport));
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(section(rows))
            .push(footer)
            .into()
    }

    /// Live session's last page: what to look at before installing (the
    /// checks that are not all right), and the install guide
    pub(super) fn install_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let issues: Vec<&readiness::Check> = self
            .readiness
            .iter()
            .flatten()
            .filter(|check| check.status >= readiness::Status::Warn)
            .collect();
        let mut rows = Vec::new();
        if let Some(worst) = issues.iter().map(|check| check.status).max() {
            let title = if issues.len() == 1 {
                tr("One thing to look at before installing").to_owned()
            } else {
                fill(
                    tr_n(
                        "{} thing to look at before installing",
                        "{} things to look at before installing",
                        issues.len() as u64,
                    ),
                    &issues.len().to_string(),
                )
            };
            let titles: Vec<&str> = issues.iter().map(|check| tr(check.title)).collect();
            rows.push(
                settings::item_row(vec![
                    status_icon(worst),
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(title))
                        .push(dim_caption(titles.join(", ")).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                    widget::button::standard(tr("Review"))
                        .on_press(Message::PageOpen(1))
                        .into(),
                ])
                .spacing(space_s)
                .into(),
            );
        }
        rows.push(
            settings::item_row(vec![
                row_icon("help-browser-symbolic"),
                two_lines(
                    text::heading(tr("Installation guide")).into(),
                    tr("Keep Windows next to it, choose where to install, the NVIDIA key."),
                ),
                widget::button::standard(tr("Open"))
                    .trailing_icon(widget::button::link::icon())
                    .on_press(Message::Run(
                        "Installation guide",
                        Action::OpenUri(install_url("")),
                    ))
                    .into(),
            ])
            .spacing(space_s)
            .into(),
        );
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(
                widget::container(widget::icon::from_name("sterenn-installer").size(128))
                    .padding([space_s, 0])
                    .center_x(Length::Fill),
            )
            .push(section(rows))
            .into()
    }

    pub(super) fn ready_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        // What is done, in one row: the look, the apps, and what works
        // differently from other systems
        let mut done = Vec::new();
        if self.look_changed {
            done.push(tr("Your look is set.").to_owned());
        }
        match (&self.install, self.install_count()) {
            (_, Some((finished, all))) => done.push(fill(
                &fill(
                    tr("Your apps are installing: {} of {}."),
                    &finished.to_string(),
                ),
                &all.to_string(),
            )),
            (Install::Done, _) => done.push(tr("Your apps are installed.").to_owned()),
            _ => {}
        }
        done.push(tr("Updates happen in the background and apply at the next restart.").to_owned());
        // (the symbol of Control Center's Update, as the rows under it)
        let done = settings::item_row(vec![
            done_disc("software-update-available-symbolic"),
            widget::column::with_capacity(2)
                .spacing(2)
                .push(text::heading(tr("Everything updates by itself")))
                .push(dim_caption(done.join(" ")).wrapping(Wrapping::Word))
                .width(Length::Fill)
                .into(),
        ])
        .spacing(space_s);
        // What the computer needs: several things in one row, so that the
        // family and the guide stay in sight (Show lists them)
        let mut computer = self.computer_rows(space_s);
        if computer.len() >= 2 && !self.computer_shown {
            let names: Vec<&str> = computer.iter().map(|(name, _)| tr(name)).collect();
            computer = vec![(
                "",
                settings::item_row(vec![
                    row_disc("computer-symbolic"),
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(fill(
                            tr_n(
                                "{} thing to look at on this computer",
                                "{} things to look at on this computer",
                                names.len() as u64,
                            ),
                            &names.len().to_string(),
                        )))
                        .push(dim_caption(names.join(", ")).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                    widget::button::standard(tr("Show"))
                        .on_press(Message::ShowComputer)
                        .into(),
                ])
                .spacing(space_s)
                .into(),
            )];
        }
        let computer: Vec<Element<'a, Message>> =
            computer.into_iter().map(|(_, row)| row).collect();
        // For the parents (administrators): the people's accounts, the
        // children's with their limits (Control Center's symbol for
        // Parental controls)
        let parental = (system::is_admin() && Path::new(PARENTAL).is_file()).then(|| {
            settings::item_row(vec![
                row_disc("preferences-system-parental-controls-symbolic"),
                two_lines(
                    text::heading(tr("Who uses this computer?")).into(),
                    tr("An account for each person. For the children: screen time, allowed sites and apps."),
                ),
                action_button(
                    "Set up",
                    "Who uses this computer?",
                    &Action::Launch(&[PARENTAL, "--family"]),
                ),
            ])
            .spacing(space_s)
        });
        let belongings = settings::item_row(vec![
            row_disc("folder-symbolic"),
            two_lines(
                text::heading(tr("Bring your things")).into(),
                tr("Files, photos from a phone, bookmarks and email from before"),
            ),
            action_button(
                "Show me how",
                "Bring your things",
                &Action::Launch(&[TOUR, "--belongings"]),
            ),
        ])
        .spacing(space_s);
        // (Control Center's symbol for its Protect your files tool)
        let backups = settings::item_row(vec![
            row_disc("security-high-symbolic"),
            two_lines(
                text::heading(tr("Protect your files")).into(),
                tr("An automatic copy of your files, on a USB drive, your network or online."),
            ),
            widget::button::standard(tr("Set up"))
                .on_press_maybe(in_path("deja-dup").then_some(Message::Run(
                    "Protect your files",
                    Action::Launch(&["deja-dup"]),
                )))
                .into(),
        ])
        .spacing(space_s);
        // (An install that did not work: a dialog, see App::dialog)
        let mut column = widget::column::with_capacity(4)
            .spacing(space_s)
            .push(settings::section().add(done));
        if !computer.is_empty() {
            column = column.push(section(computer));
        }
        let mut things = settings::section();
        if let Some(parental) = parental {
            things = things.add(parental);
        }
        let things = things.add(belongings).add(backups);
        // Where the tour stays, and the documentation as a link
        let last_line = widget::row::with_capacity(2)
            .spacing(space_s)
            .align_y(Alignment::Center)
            .push(
                style::caption(tr(
                    "This tour stays in your apps as “First steps”, next to “Keyboard shortcuts”.",
                ))
                .wrapping(Wrapping::Word)
                // (the link keeps its words on one line, the sentence wraps)
                .width(Length::Fill),
            )
            .push(style::web_link(
                tr("Sterenn OS guide"),
                Message::Run("Sterenn OS guide", Action::OpenUri(docs_url())),
            ))
            .apply(widget::container)
            .center_x(Length::Fill);
        column.push(things).push(last_line).into()
    }
}

/// A symbol on an accent disc in front of a row: every row of the tour
/// that is not an app's (an app's own icon stands for the app)
pub(super) fn row_disc<'a>(symbol: &'static str) -> Element<'a, Message> {
    widget::container(style::icon_disc(symbol, 32))
        .center_x(ROW_START)
        .into()
}

/// The same, done: the green tick on the disc's edge (style::mark), so
/// that a row done keeps the look of the rows beside it. The disc stays
/// where it was, the tick a little out of it, off its symbol.
pub(super) fn done_disc<'a>(symbol: &'static str) -> Element<'a, Message> {
    let disc = widget::container(style::icon_disc(symbol, 32)).center(Length::Fixed(38.0));
    widget::container(style::marked(disc.into(), style::mark(Mark::Done, false)))
        .center_x(ROW_START)
        .into()
}

/// The origin cards: a tile, with an accent border when chosen
pub(super) fn card_style(selected: bool) -> theme::Button {
    crate::style::tile_style(selected)
}

/// What the card of a row's button says did not work: the button's words
/// ("Open Firefox"), or the title of the row when they are a single word
/// that says too little on its own ("Try", "Open", "Updates")
pub(super) fn card_title(row: &'static str, label: &'static str) -> &'static str {
    if label.contains(' ') { label } else { row }
}

/// A row of a page: title (keys as keys, "A → B" with an arrow), caption
/// and maybe a button
pub(super) fn row_view<'a>(row: &'a Row, space_s: u16) -> Element<'a, Message> {
    let mut items = vec![two_lines(title_line(tr(row.title)), tr(row.caption))];
    if let Some((label, action)) = &row.button {
        items.push(action_button(label, card_title(row.title, label), action));
    }
    settings::item_row(items).spacing(space_s).into()
}

/// Rows in a COSMIC settings section
pub(super) fn section<'a>(rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    rows.into_iter()
        .fold(settings::section(), |section, row| section.add(row))
        .into()
}

/// A row's text: a first line, and a caption under it (like the screen
/// reader row of cosmic-initial-setup's accessibility page)
pub(super) fn two_lines<'a>(
    first: Element<'a, Message>,
    caption: &'static str,
) -> Element<'a, Message> {
    widget::column::with_capacity(2)
        .spacing(2)
        .push(first)
        .push(with_keys(caption))
        .width(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The card of a button that did not work is named after the button,
    /// or after its row when the button's one word says too little
    #[test]
    fn card_titles() {
        assert_eq!(
            card_title("Bookmarks and passwords", "Open Firefox"),
            "Open Firefox"
        );
        assert_eq!(card_title("Finder → Files", "Try"), "Finder → Files");
        assert_eq!(
            card_title("The system is an image", "Updates"),
            "The system is an image"
        );
    }
}
