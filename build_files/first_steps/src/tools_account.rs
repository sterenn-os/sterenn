// Sterenn OS Tools: whose account the window is open in, at the start of
// its header bar: picture, first name and role. A parent who opens Tools in
// a child's session sees it at once.

use super::*;
use std::path::Path;

pub const TEXTS: &[&str] = &["Administrator account", "Standard account", "Child account"];

/// The pictures AccountsService keeps, one file per login
const PICTURES: &str = "/var/lib/AccountsService/icons";
/// The picture of an account that chose none, as on the login screen
const DEFAULT_PICTURE: &str = "pop-robot.png";
/// The picture's side in the header bar; drawn at twice that for sharp
/// edges on a scaled display
const SIDE: u16 = 24;

pub struct Account {
    name: String,
    role: &'static str,
    picture: Option<widget::image::Handle>,
}

impl Account {
    /// The account this window runs in
    pub fn current() -> Self {
        let login = std::env::var("USER").unwrap_or_default();
        let pixels = u32::from(SIDE) * 2;
        Account {
            name: system::first_name_of(&login),
            role: role(system::is_admin(), housekeeping::is_child()),
            picture: style::rounded_picture(&Path::new(PICTURES).join(&login), pixels).or_else(
                || {
                    let default = Path::new(system::AVATARS).join(DEFAULT_PICTURE);
                    style::rounded_picture(&default, pixels)
                },
            ),
        }
    }

    /// "[picture] Marie · Administrator account"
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
        row.push(style::row_title(self.name.as_str()))
            .push(style::dim_text(format!("· {}", tr(self.role))))
            .apply(widget::container)
            .padding([0, 8])
            .into()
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
}
