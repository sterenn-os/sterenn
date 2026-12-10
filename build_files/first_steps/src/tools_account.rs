// Control Center: whose account the window is open in, at the start of
// its header bar: picture, first name and role. A parent who opens Tools in
// a child's session sees it at once. A child's window opens on Make it
// yours and leaves out For experienced users (tools.rs, tools_menu.rs,
// overview_search.rs).

use super::*;
use std::path::Path;

pub const TEXTS: &[&str] = &["Administrator account", "Standard account", "Child account"];

/// The pictures AccountsService keeps, one file per login
const PICTURES: &str = "/var/lib/AccountsService/icons";
/// The picture of an account that chose none, as on the login screen
const DEFAULT_PICTURE: &str = "pop-robot.png";
/// The picture's side in the header bar, then on Make it yours' row
/// (more_views.rs); drawn at twice that for sharp edges on a scaled display
const SIDE: u16 = 24;
pub const LOOK_SIDE: u16 = 32;
/// Under this window width, the role leaves the header bar first, so that
/// the search keeps its size: with the role, the account takes up to about
/// 320 px, the window's buttons 120 and the search 340
const ROLE_ROOM: f32 = 840.0;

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
        widget::tooltip(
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
        )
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
/// parental_access.rs), a child neither it nor For experienced users
pub fn offered(tool: Tool) -> bool {
    offered_to(tool, child())
}

fn offered_to(tool: Tool, child: bool) -> bool {
    match tool {
        Tool::Parental | Tool::Advanced | Tool::RemoteHelp => !child,
        _ => true,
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
        assert!(offered_to(Tool::Parental, false));
        assert!(!offered_to(Tool::Parental, true));
        assert!(offered_to(Tool::Advanced, false));
        assert!(!offered_to(Tool::Advanced, true));
        assert!(offered_to(Tool::RemoteHelp, false));
        assert!(!offered_to(Tool::RemoteHelp, true));
        assert!(offered_to(Tool::Look, true));
    }
}
