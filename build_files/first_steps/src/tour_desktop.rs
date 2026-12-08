// The first steps tour's "Your desktop" page: the screen drawn small, with
// the layout chosen on the page before (top bar and dock, or one bar at the
// bottom), then where to find the apps, the search, Control Center and
// the power menu, each with its real icon.

use super::*;
use cosmic::iced::widget::Stack;
use cosmic::iced::{Background, Border, Color, ContentFit};

pub(super) const TITLE: &str = "Your desktop";
pub(super) const DESCRIPTION: &str =
    "Where your apps and settings are. Each button does the real thing.";

/// Something to find on the desktop: its icon as the panel or the dock
/// shows it, its title, where it is with the panel and the dock, then with
/// the bar at the bottom, and its button
struct Spot {
    icon: &'static str,
    title: &'static str,
    top: &'static str,
    bottom: &'static str,
    button: Option<(&'static str, Action)>,
}

fn spots() -> [Spot; 4] {
    const SEARCH: &str = "The button next to it, or the Super key (the one with the Windows logo): type the name of an app, then Enter.";
    // ("panel" and "bar": the words of the layout cards on the page before)
    [
        Spot {
            icon: "com.system76.CosmicAppLibrary",
            title: "All your apps",
            top: "The first button of the panel, at the top. Super + A opens it too.",
            bottom: "The first button of the bar, at the bottom left. Super + A opens it too.",
            button: Some(("Open", Action::Try(Try::AppLibrary))),
        },
        Spot {
            icon: "com.system76.CosmicLauncher",
            title: "Search",
            top: SEARCH,
            bottom: SEARCH,
            button: Some(("Try", Action::Try(Try::Launcher))),
        },
        Spot {
            icon: "sterenn-tools",
            title: "Control Center",
            top: "The Sterenn OS icon, first in the dock: updates, backups, printers and help.",
            bottom: "The Sterenn OS icon, first of the apps in the bar: updates, backups, printers and help.",
            button: Some(("Open", Action::Launch(&[TOOLS]))),
        },
        Spot {
            icon: POWER,
            title: "Wi-Fi, sound and shutting down",
            top: "On the right of the panel: click an icon to open its menu.",
            bottom: "On the right of the bar: click an icon to open its menu.",
            button: None,
        },
    ]
}

/// The power menu's icon, in the panel's status icons
const POWER: &str = "system-shutdown-symbolic";

/// The page's texts outside its title and description, for the
/// translation check
pub(super) fn texts() -> Vec<&'static str> {
    spots()
        .into_iter()
        .flat_map(|spot| {
            [spot.title, spot.top, spot.bottom]
                .into_iter()
                .chain(spot.button.map(|(label, _)| label))
        })
        .collect()
}

/// The dock's apps: the person's favorites, else Sterenn OS's
const FAVORITES: &str = "cosmic/com.system76.CosmicAppList/v1/favorites";
/// Control Center's launcher, first in the dock
const TOOLS_ID: &str = "io.github.sterenn_os.Tools";
/// As many as the drawing holds
const DOCK_MAX: usize = 9;

/// The dock's apps, read once: (launcher id, icon)
static DOCK: std::sync::LazyLock<Vec<(String, String)>> = std::sync::LazyLock::new(|| {
    let text = std::fs::read_to_string(system::xdg("XDG_CONFIG_HOME", ".config").join(FAVORITES))
        .or_else(|_| std::fs::read_to_string(Path::new("/usr/share").join(FAVORITES)))
        .unwrap_or_default();
    favorites(&text)
        .into_iter()
        .take(DOCK_MAX)
        .map(|id| {
            let icon = tour_child::launcher(&id)
                .and_then(|path| std::fs::read_to_string(path).ok())
                .and_then(|entry| {
                    entry
                        .lines()
                        .find_map(|line| line.strip_prefix("Icon="))
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| id.clone());
            (id, icon)
        })
        .collect()
});

/// The launcher ids of a favorites file (cosmic-app-list's), none when it
/// is not one
fn favorites(text: &str) -> Vec<String> {
    ron::from_str(text).unwrap_or_default()
}

/// The drawing's height: the wallpaper's middle cut out, the bars kept
const DRAWING_HEIGHT: f32 = 136.0;

/// A bar of the drawing: the panel's color, rounded like it
fn bar_style(radius: [f32; 4]) -> theme::Container<'static> {
    theme::Container::custom(move |theme| {
        let cosmic = theme.cosmic();
        let mut color = Color::from(cosmic.bg_color());
        color.a = 0.9;
        cosmic::iced::widget::container::Style {
            background: Some(Background::Color(color)),
            icon_color: Some(cosmic.on_bg_color().into()),
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
}

/// What the rows talk about, ringed in the accent color in the drawing
fn ringed<'a>(content: impl Into<Element<'a, Message>>, padding: [u16; 2]) -> Element<'a, Message> {
    widget::container(content)
        .padding(padding)
        .class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                border: Border {
                    radius: 16.0.into(),
                    width: 2.0,
                    color: theme.cosmic().accent_color().into(),
                },
                ..Default::default()
            }
        }))
        .into()
}

fn icon<'a>(name: &str, size: u16) -> Element<'a, Message> {
    widget::icon::from_name(name.to_owned()).size(size).into()
}

impl<T: Tour> App<T> {
    pub(super) fn desktop_view(&self, space_s: u16) -> Element<'_, Message> {
        let rows = spots()
            .into_iter()
            .map(|spot| {
                let caption = if self.bottom_bar {
                    spot.bottom
                } else {
                    spot.top
                };
                let symbol = if spot.icon == POWER {
                    icon(POWER, 16)
                        .apply(widget::container)
                        .center(Length::Fixed(32.0))
                        .class(bar_style([16.0; 4]))
                        .apply(widget::container)
                        .center_x(Length::Fixed(40.0))
                        .into()
                } else {
                    // The size of the other pages' row icons
                    icon(spot.icon, 40)
                };
                let mut items = vec![
                    symbol,
                    two_lines(text::heading(tr(spot.title)).into(), tr(caption)),
                ];
                if let Some((label, action)) = &spot.button {
                    items.push(action_button(label, spot.title, action));
                }
                settings::item_row(items).spacing(space_s).into()
            })
            .collect();
        widget::column::with_capacity(2)
            .spacing(space_s)
            .push(self.desktop_drawing())
            .push(section(rows))
            .into()
    }

    /// The screen drawn small: the wallpaper chosen, and the bars with their
    /// real icons, those the rows talk about ringed
    fn desktop_drawing(&self) -> Element<'_, Message> {
        let space_xxs = theme::spacing().space_xxs;
        let wallpaper = self
            .wallpapers
            .iter()
            .find(|(path, _)| self.wallpaper.as_ref() == Some(path))
            .or(self.wallpapers.first())
            .map(|(_, handle)| {
                Element::from(
                    widget::image(handle.clone())
                        .content_fit(ContentFit::Cover)
                        .border_radius([12.0; 4])
                        .width(Length::Fill)
                        .height(Length::Fill),
                )
            })
            .unwrap_or_else(|| {
                widget::container(widget::space::horizontal())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .class(theme::Container::custom(|theme| {
                        cosmic::iced::widget::container::Style {
                            background: Some(Background::Color(
                                theme.cosmic().accent_color().into(),
                            )),
                            border: Border {
                                radius: 12.0.into(),
                                ..Default::default()
                            },
                            ..Default::default()
                        }
                    }))
                    .into()
            });
        let buttons = || {
            widget::row::with_capacity(3)
                .spacing(2)
                .align_y(Alignment::Center)
                .push(ringed(icon("com.system76.CosmicAppLibrary", 20), [2, 2]))
                .push(ringed(icon("com.system76.CosmicLauncher", 20), [2, 2]))
                .push(icon("com.system76.CosmicWorkspaces", 20))
        };
        let status = || {
            let icons = [
                "network-wireless-symbolic",
                "audio-volume-high-symbolic",
                POWER,
            ];
            let row = icons.iter().fold(
                widget::row::with_capacity(3)
                    .spacing(10)
                    .align_y(Alignment::Center),
                |row, name| row.push(icon(name, 14)),
            );
            ringed(row, [4, 8])
        };
        let apps = |size: u16| {
            DOCK.iter().fold(
                widget::row::with_capacity(DOCK_MAX)
                    .spacing(6)
                    .align_y(Alignment::Center),
                |row, (id, name)| {
                    row.push(if id == TOOLS_ID {
                        ringed(icon(name, size), [2, 2])
                    } else {
                        icon(name, size)
                    })
                },
            )
        };
        let bars: Element<'_, Message> = if self.bottom_bar {
            let bar = widget::row::with_capacity(4)
                .spacing(10)
                .align_y(Alignment::Center)
                .push(buttons())
                .push(apps(20))
                .push(widget::space::horizontal())
                .push(status())
                .padding([4, 8])
                .apply(widget::container)
                .width(Length::Fill)
                .class(bar_style([0.0, 0.0, 12.0, 12.0]));
            widget::column::with_capacity(2)
                .push(widget::space::vertical())
                .push(bar)
                .into()
        } else {
            let panel = widget::row::with_capacity(3)
                .spacing(24)
                .align_y(Alignment::Center)
                .push(buttons())
                .push(status())
                .padding([3, 8])
                .apply(widget::container)
                .class(bar_style([15.0; 4]));
            let dock = apps(28)
                .padding([4, 8])
                .apply(widget::container)
                .class(bar_style([12.0; 4]));
            widget::column::with_capacity(3)
                .padding(space_xxs)
                .align_x(Alignment::Center)
                .push(panel)
                .push(widget::space::vertical())
                .push(dock)
                .width(Length::Fill)
                .into()
        };
        Stack::with_children(vec![wallpaper, bars])
            .width(Length::Fill)
            .height(Length::Fixed(DRAWING_HEIGHT))
            .into()
    }
}

#[cfg(test)]
mod tests {
    /// The page says Control Center is first in the dock: so it is in
    /// Sterenn OS's dock
    #[test]
    fn tools_first_in_the_dock() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../system_files/usr/share")
            .join(super::FAVORITES);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let ids = super::favorites(&text);
        assert_eq!(ids.first().map(String::as_str), Some(super::TOOLS_ID));
        assert!(ids.len() <= super::DOCK_MAX, "{ids:?}");
    }
}
