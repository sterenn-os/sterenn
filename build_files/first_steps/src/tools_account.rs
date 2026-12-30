// Control Center: whose account the window is open in, at the start of
// its header bar: picture, first name and role. A parent who opens Tools in
// a child's session sees it at once. A child's window opens on Make it
// yours and leaves out Advanced (tools.rs, tools_menu.rs,
// overview_search.rs). The live ISO's trial session says so instead, opens
// on Install apps and keeps only what works before installing.

use super::*;
use std::path::Path;

pub const TEXTS: &[&str] = &[
    "Administrator account",
    "Standard account",
    "Child account",
    TRIAL,
    TRIAL_KEEPS,
];

/// The live ISO's header, in place of the account
const TRIAL: &str = "Trial session";
const TRIAL_KEEPS: &str = "nothing is kept";

/// The pictures AccountsService keeps, one file per login
const PICTURES: &str = "/var/lib/AccountsService/icons";
/// The picture of an account that chose none, as on the login screen
const DEFAULT_PICTURE: &str = "pop-robot.png";
/// The picture's side in the header bar, then on Make it yours' row
/// (more_views.rs). Drawn at twice that for sharp edges on a scaled display
const SIDE: u16 = 24;
pub const LOOK_SIDE: u16 = 32;
/// Under this window width, the role leaves the header bar first, so that
/// the search keeps its size: with the role, the account takes up to about
/// 320 px, the search 340, the switch to the tiles 80 and the window's
/// buttons 120
const ROLE_ROOM: f32 = 920.0;

pub struct Account {
    name: String,
    role: &'static str,
    picture: Option<widget::image::Handle>,
    look_picture: Option<widget::image::Handle>,
    /// Whether the window is wide enough for the role
    wide: bool,
}

impl Account {
    /// The account this window runs in
    pub fn current() -> Self {
        let login = std::env::var("USER").unwrap_or_default();
        Account {
            name: system::first_name_of(&login),
            role: role(system::is_admin(), housekeeping::is_child()),
            picture: picture(&login, SIDE),
            look_picture: picture(&login, LOOK_SIDE),
            wide: true,
        }
    }

    /// The window's new width (tools.rs)
    pub fn fit(&mut self, window_width: f32) {
        self.wide = window_width >= ROLE_ROOM;
    }

    /// A picture just picked in Your picture (tools_picture.rs): the copy
    /// AccountsService keeps is made a moment later
    pub fn set_picture(&mut self, path: &Path) {
        if let Some(picture) = style::round_picture(path, u32::from(SIDE) * 2) {
            self.picture = Some(picture);
        }
        if let Some(picture) = style::round_picture(path, u32::from(LOOK_SIDE) * 2) {
            self.look_picture = Some(picture);
        }
    }

    /// The picture for Make it yours' row
    pub fn look_picture(&self) -> Option<widget::image::Handle> {
        self.look_picture.clone()
    }

    /// "[picture] Marie · Administrator account", a button to Your picture
    pub fn view(&self) -> Element<'_, Message> {
        if sterenn_apps::live::session() {
            return self.trial_view();
        }
        let mut row = widget::row::with_capacity(3)
            .spacing(8)
            .align_y(Alignment::Center);
        if let Some(picture) = &self.picture {
            row = row.push(
                widget::image(picture.clone())
                    .width(Length::Fixed(f32::from(SIDE)))
                    .height(Length::Fixed(f32::from(SIDE))),
            );
        }
        let row = row.push(style::row_title(self.name.as_str())).push_maybe(
            self.wide
                .then(|| style::dim_text(format!("· {}", tr(self.role)))),
        );
        // The text in its usual colors, a light background under the mouse
        fn style(theme: &cosmic::Theme, focused: bool, hover: bool) -> widget::button::Style {
            let cosmic = theme.cosmic();
            let mut style = widget::button::Style::new();
            style.text_color = Some(cosmic.on_bg_color().into());
            if hover {
                let mut shade = cosmic.on_bg_color();
                shade.alpha = 0.08;
                style.background = Some(cosmic::iced::Color::from(shade).into());
            }
            style.border_radius = cosmic.corner_radii.radius_s.into();
            if focused {
                style.outline_width = 2.0;
                style.outline_color = cosmic.accent.base.into();
            }
            style
        }
        // (over the menu's first entry)
        sterenn_apps::tip::beside(
            widget::button::custom(row)
                .class(theme::Button::Custom {
                    active: Box::new(|focused, theme| style(theme, focused, false)),
                    disabled: Box::new(|theme| style(theme, false, false)),
                    hovered: Box::new(|focused, theme| style(theme, focused, true)),
                    pressed: Box::new(|focused, theme| style(theme, focused, true)),
                })
                .padding([4, 8])
                .name(tr(Tool::Picture.title()))
                .on_press(Message::Open(Some(Tool::Picture))),
            text::body(tr(Tool::Picture.title())),
            widget::tooltip::Position::Bottom,
            sterenn_apps::tip::A_MOMENT,
        )
    }
}

impl Account {
    /// The trial session: what it is, with the symbol of the tour's Try
    /// (nothing to open)
    fn trial_view(&self) -> Element<'_, Message> {
        widget::row::with_capacity(3)
            .spacing(8)
            .align_y(Alignment::Center)
            .push(crate::common::symbol("media-playback-start-symbolic", 16))
            .push(style::row_title(tr(TRIAL)))
            .push_maybe(
                self.wide
                    .then(|| style::dim_text(format!("· {}", tr(TRIAL_KEEPS)))),
            )
            .padding([4, 8])
            .into()
    }
}

/// An account's picture, `side` pixels wide (drawn at twice that), as the
/// login screen shows it: the one chosen, else the robot
pub fn picture(login: &str, side: u16) -> Option<widget::image::Handle> {
    let pixels = u32::from(side) * 2;
    style::round_picture(&picture_file(login), pixels).or_else(|| {
        let default = Path::new(system::AVATARS).join(DEFAULT_PICTURE);
        style::round_picture(&default, pixels)
    })
}

/// The copy of a login's picture that AccountsService keeps (and the login
/// screen shows)
pub fn picture_file(login: &str) -> std::path::PathBuf {
    Path::new(PICTURES).join(login)
}

/// Whether this account is a child of Parental controls (an administrator
/// whose account still has rules is not). Read once: the account does not
/// change while the window is open.
pub fn child() -> bool {
    static CHILD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CHILD.get_or_init(|| !system::is_admin() && housekeeping::is_child())
}

/// Whether this account gets a tool: every adult gets Parental controls (an
/// adult who is not an administrator unlocks it with a parent's password,
/// parental_access.rs), a child neither it nor Advanced. The trial session
/// gets what works before installing: apps, the look, the devices and
/// what the computer is made of.
pub fn offered(tool: Tool) -> bool {
    offered_to(tool, child(), sterenn_apps::live::session())
}

fn offered_to(tool: Tool, child: bool, live: bool) -> bool {
    match tool {
        Tool::Apps
        | Tool::WebApps
        | Tool::Fonts
        | Tool::Look
        | Tool::Print
        | Tool::Phone
        | Tool::Tablet
        | Tool::Inside
        | Tool::Battery => true,
        _ if live => false,
        Tool::Parental | Tool::Advanced | Tool::RemoteHelp => !child,
        _ => true,
    }
}

/// Whether the menu has an entry: the tool it opens, or a theme with at
/// least one tool for this account
pub fn section_offered(section: Section) -> bool {
    match section.page() {
        Some(tool) => offered(tool),
        None => section.tools().iter().any(|tool| offered(*tool)),
    }
}

/// An administrator whose account still has rules is an administrator
fn role(admin: bool, child: bool) -> &'static str {
    match (admin, child) {
        (true, _) => "Administrator account",
        (false, true) => "Child account",
        (false, false) => "Standard account",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_role_per_account() {
        assert_eq!(role(true, false), "Administrator account");
        assert_eq!(role(true, true), "Administrator account");
        assert_eq!(role(false, true), "Child account");
        assert_eq!(role(false, false), "Standard account");
    }

    #[test]
    fn a_child_gets_neither_the_parents_tools_nor_the_experts() {
        assert!(offered_to(Tool::Parental, false, false));
        assert!(!offered_to(Tool::Parental, true, false));
        assert!(offered_to(Tool::Advanced, false, false));
        assert!(!offered_to(Tool::Advanced, true, false));
        assert!(offered_to(Tool::RemoteHelp, false, false));
        assert!(!offered_to(Tool::RemoteHelp, true, false));
        assert!(offered_to(Tool::Look, true, false));
        // (an adult gets every tool)
        assert!(
            Tool::ALL
                .into_iter()
                .all(|tool| offered_to(tool, false, false))
        );
    }

    /// The trial session keeps what works before installing: the menu
    /// shows Install apps, Make it yours, Devices and Your computer
    #[test]
    fn the_trial_session_gets_what_works_before_installing() {
        let offered: Vec<Tool> = Tool::ALL
            .into_iter()
            .filter(|tool| offered_to(*tool, false, true))
            .collect();
        assert_eq!(
            offered,
            [
                Tool::Apps,
                Tool::WebApps,
                Tool::Print,
                Tool::Tablet,
                Tool::Phone,
                Tool::Inside,
                Tool::Battery,
                Tool::Look,
                Tool::Fonts,
            ]
        );
        let entries: Vec<Section> = crate::tool_list::SECTIONS
            .into_iter()
            .filter(|section| match section.page() {
                Some(tool) => offered_to(tool, false, true),
                None => section
                    .tools()
                    .iter()
                    .any(|tool| offered_to(*tool, false, true)),
            })
            .collect();
        assert_eq!(
            entries,
            [
                Section::Apps,
                Section::Look,
                Section::Devices,
                Section::Computer
            ]
        );
    }
}
