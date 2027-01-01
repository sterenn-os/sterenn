// The application ID of each window, and the tours' small windows, each
// opened by its own launcher or by a file: what a downloaded .exe, .msi,
// .deb or .rpm opens (sterenn-tour --open), "Send without a cable" and
// "Bring your things".

use super::*;

/// Application ID of each window: the name of its launcher (.desktop file),
/// which gives the window its name and icon in the dock
pub(super) trait Tour: 'static {
    const APP_ID: &'static str;
}
pub(super) struct FirstStepsTour;
impl Tour for FirstStepsTour {
    const APP_ID: &'static str = "io.github.sterenn_os.FirstSteps";
}
pub(super) struct LiveTour;
impl Tour for LiveTour {
    const APP_ID: &'static str = "io.github.sterenn_os.Welcome";
}
pub(super) struct OpenDialog;
impl Tour for OpenDialog {
    const APP_ID: &'static str = "io.github.sterenn_os.OpenPackage";
}
pub(super) struct BelongingsDialog;
impl Tour for BelongingsDialog {
    const APP_ID: &'static str = "io.github.sterenn_os.Belongings";
}
pub(super) struct ShortcutsApp;
impl Tour for ShortcutsApp {
    const APP_ID: &'static str = "io.github.sterenn_os.Shortcuts";
}

/// Runs Windows programs
const BOTTLES: &str = "com.usebottles.bottles";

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
        // (the store takes the words to look for, and nothing else)
        let search = if term.is_empty() {
            Vec::new()
        } else {
            vec![term]
        };
        let bottles = || {
            let file = file.to_string_lossy();
            ["run", BOTTLES, &file].map(str::to_owned).to_vec()
        };
        let mut buttons = widget::row::with_capacity(4)
            .spacing(space_s)
            .padding([space_m, space_l, space_l, space_l])
            .push(widget::space::horizontal())
            .push(widget::button::standard(tr("Close")).on_press(Message::Exit));
        if kind == Package::Windows && self.installed.contains(BOTTLES) {
            buttons = buttons.push(
                widget::button::standard(tr("Open with Bottles")).on_press_maybe(
                    (!self.leaving)
                        .then(|| Message::Open("Open with Bottles", "flatpak", bottles())),
                ),
            );
        }
        // (Its buttons rest while the program they started opens: the
        // window closes once it runs)
        buttons = buttons.push(widget::button::suggested(search_label).on_press_maybe(
            (!self.leaving).then_some(Message::Open("Open COSMIC Store", "cosmic-store", search)),
        ));
        // (the whole width: the title stays at the margin whatever the
        // length of the texts)
        let content = widget::column::with_capacity(4)
            .spacing(space_m)
            .padding([space_l, space_l, 0, space_l])
            .width(Length::Fill)
            .push(
                text::title3(fill(tr("“{}” does not install here"), &name))
                    .wrapping(Wrapping::Word),
            )
            .push(text::body(tr(explanation)).wrapping(Wrapping::Word))
            .push(style::caption(tr(hint)).wrapping(Wrapping::Word))
            // The site's table of Windows and Mac programs and their
            // equivalents (a link: the buttons row is full)
            .push_maybe((kind == Package::Windows).then(|| {
                style::web_link(
                    tr("See the equivalents of Windows programs"),
                    Message::Run(
                        "See the equivalents of Windows programs",
                        Action::Guide("docs/apps/#alternatives"),
                    ),
                )
            }));
        // A translation that takes more lines, or a small screen, scrolls
        // the text and keeps the buttons whole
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
