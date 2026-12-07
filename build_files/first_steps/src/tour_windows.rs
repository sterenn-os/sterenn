// The tours' small windows, each opened by its own launcher or by a file:
// what a downloaded .exe, .msi, .deb or .rpm opens (sterenn-tour --open),
// "Send without a cable" and "Bring your things".

use super::*;

/// A file name short enough for a title: long ones keep their start and
/// their end ("google-chrome-st…amd64.deb")
pub(super) fn short_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= 32 {
        return name.into_owned();
    }
    let start: String = chars[..18].iter().collect();
    let end: String = chars[chars.len() - 12..].iter().collect();
    format!("{start}…{end}")
}

impl<T: Tour> App<T> {
    /// The window a downloaded .exe, .msi, .deb or .rpm file opens
    pub(super) fn open_view<'a>(&'a self, file: &'a Path) -> Element<'a, Message> {
        let cosmic_theme::Spacing {
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let kind = system::package_kind(file);
        let name = short_name(file);
        let term = system::search_term(file);
        let explanation = match kind {
            Package::Windows => {
                "This is a Windows program. On Sterenn OS, apps come from COSMIC Store: most well-known apps are there, or a good alternative."
            }
            Package::Debian => {
                "This is a package for Debian and Ubuntu. On Sterenn OS, apps come from COSMIC Store: most well-known apps are there, or a good alternative."
            }
            Package::Rpm => {
                "This is a package for Fedora. Sterenn OS’s system is a read-only image: apps come from COSMIC Store instead. Most well-known apps are there, or a good alternative."
            }
        };
        let hint = match kind {
            Package::Windows => {
                "A Windows program with no equivalent? Bottles, in COSMIC Store, runs some of them."
            }
            _ => {
                "For advanced users: distrobox installs it in a container of another distribution."
            }
        };
        let search_label = if term.is_empty() {
            tr("Open COSMIC Store").to_owned()
        } else {
            fill(tr("Search for “{}” in COSMIC Store"), &term)
        };
        let search: &'static [&'static str] = if term.is_empty() {
            &["cosmic-store"]
        } else {
            Box::leak(Box::new(["cosmic-store", Box::leak(term.into_boxed_str())]))
        };
        let mut buttons = widget::row::with_capacity(4)
            .spacing(space_s)
            .padding([space_m, space_l, space_l, space_l])
            .push(widget::space::horizontal())
            .push(widget::button::standard(tr("Close")).on_press(Message::Exit));
        if kind == Package::Windows && self.installed.contains("com.usebottles.bottles") {
            buttons = buttons.push(
                widget::button::standard(tr("Open with Bottles")).on_press_maybe(
                    (!self.leaving).then_some(Message::OpenWith(
                        "Open with Bottles",
                        &["flatpak", "run", "com.usebottles.bottles"],
                    )),
                ),
            );
        }
        // (Its buttons rest while the program they started opens: the
        // window closes once it runs)
        buttons = buttons.push(widget::button::suggested(search_label).on_press_maybe(
            (!self.leaving).then_some(Message::OpenWith("Open COSMIC Store", search)),
        ));
        let content = widget::column::with_capacity(4)
            .spacing(space_m)
            .padding([space_l, space_l, 0, space_l])
            .push(
                text::title3(fill(tr("“{}” does not install here"), &name))
                    .wrapping(Wrapping::Word),
            )
            .push(text::body(tr(explanation)).wrapping(Wrapping::Word))
            .push(text::caption(tr(hint)).wrapping(Wrapping::Word))
            // The site's table of Windows and Mac programs and their
            // equivalents (a link: the buttons row is full)
            .push_maybe((kind == Package::Windows).then(|| {
                style::web_link(
                    tr("See the equivalents of Windows programs"),
                    Message::Run(
                        "See the equivalents of Windows programs",
                        Action::OpenUri(format!("{}apps/#alternatives", docs_url())),
                    ),
                )
            }));
        // A translation that takes more lines, or a small screen, scrolls
        // the text and keeps the buttons whole
        style::above_buttons(content, buttons, f32::INFINITY)
    }

    /// "Send without a cable": how to get photos and files from a phone
    /// with LocalSend (from the "Bring your things" page)
    pub(super) fn phone_view(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_xxs,
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let steps = [
            "On the phone, scan this code and install LocalSend (Play Store or App Store).",
            "Open LocalSend here and on the phone, on the same Wi-Fi.",
            "On the phone, pick the photos, then this computer. They arrive in Downloads. It works the other way too.",
        ]
        .into_iter()
        .enumerate()
        .fold(
            widget::column::with_capacity(3).spacing(space_s),
            |column, (i, step)| {
                column.push(
                    widget::row::with_capacity(2)
                        .spacing(space_s)
                        .align_y(Alignment::Start)
                        .push(text::heading(format!("{}.", i + 1)))
                        .push(text::body(tr(step)).wrapping(Wrapping::Word).width(Length::Fill)),
                )
            },
        );
        let mut middle = widget::row::with_capacity(2)
            .spacing(space_m)
            .align_y(Alignment::Center);
        if Path::new(LOCALSEND_QR).exists() {
            middle = middle.push(
                widget::svg(widget::svg::Handle::from_path(LOCALSEND_QR))
                    .width(140)
                    .height(140),
            );
        }
        middle = middle.push(steps);
        let open = widget::button::suggested(tr("Open LocalSend"));
        let open = if self.installed.contains("org.localsend.localsend_app") && !self.leaving {
            open.on_press(Message::OpenWith("Open LocalSend", LOCALSEND))
        } else {
            open
        };
        let content = widget::column::with_capacity(3)
            .spacing(space_m)
            .padding([space_l, space_l, 0, space_l])
            .push(text::title3(tr("Send without a cable")))
            .push(
                text::caption(tr("With LocalSend, already on this computer. The files go straight through your Wi-Fi, encrypted, not through the internet."))
                    .wrapping(Wrapping::Word),
            )
            .push(middle);
        let buttons = widget::row::with_capacity(3)
            .spacing(space_xxs.max(space_s))
            .padding([space_m, space_l, space_l, space_l])
            .push(widget::space::horizontal())
            .push(widget::button::standard(tr("Close")).on_press(Message::Exit))
            .push(open);
        style::above_buttons(content, buttons, f32::INFINITY)
    }

    /// "Bring your things": files, photos, bookmarks and email from the
    /// old computer (from the last page of the tour)
    pub(super) fn belongings_view(&self) -> Element<'_, Message> {
        let cosmic_theme::Spacing {
            space_s,
            space_m,
            space_l,
            ..
        } = theme::spacing();
        let rows = BELONGINGS
            .iter()
            .map(|row| row_view(row, space_s))
            .collect();
        let content = widget::column::with_capacity(2)
            .spacing(space_m)
            .padding([space_l, space_l, 0, space_l])
            .push(text::title3(tr("Bring your things")))
            .push(section(rows));
        let buttons = widget::row::with_capacity(2)
            .padding([space_m, space_l, space_l, space_l])
            .push(widget::space::horizontal())
            .push(widget::button::standard(tr("Close")).on_press(Message::Exit));
        style::above_buttons(content, buttons, f32::INFINITY)
    }
}
