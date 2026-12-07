// Sterenn OS Tools: every change a button of more.rs makes. Its command (the
// same as in a terminal), the title of its row, the question asked first
// when it cannot be undone in one click, and what is said when it worked.

use super::{TOOLS_HELPER, UPDATES_HELPER};

/// Every change a button makes
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Job {
    BatteryLimit(bool),
    Nvidia,
    DriverKey,
    Firmware,
    Fonts(bool),
    Vms(bool),
    FlatPark(bool),
    Dark(bool),
    ResetTheme,
    ResetConfig,
    /// OpenTabletDriver, for every account
    TabletDriver(bool),
    /// ROG Control Center and its service, on an ASUS laptop
    Asus,
}

impl Job {
    /// The program that does it, and its arguments
    pub(super) fn command(self) -> (&'static str, Vec<&'static str>) {
        let ujust = |args: &[&'static str]| ("ujust", args.to_vec());
        let on_off = |on: bool| if on { "on" } else { "off" };
        match self {
            Job::BatteryLimit(on) => ujust(&["toggle-battery-limit", on_off(on)]),
            Job::Nvidia => ("pkexec", vec![UPDATES_HELPER, "edition", "nvidia"]),
            Job::DriverKey => ("pkexec", vec![TOOLS_HELPER, "driver-key"]),
            Job::Firmware => ("systemctl", vec!["reboot", "--firmware-setup"]),
            Job::Fonts(true) => ujust(&["install-microsoft-fonts", "yes"]),
            Job::Fonts(false) => ujust(&["remove-microsoft-fonts"]),
            Job::Vms(true) => ujust(&["install-vms"]),
            Job::Vms(false) => ujust(&["remove-vms"]),
            Job::FlatPark(on) => ujust(&["toggle-flatpark", on_off(on)]),
            Job::Dark(true) => ujust(&["toggle-dark-mode", "dark"]),
            Job::Dark(false) => ujust(&["toggle-dark-mode", "light"]),
            Job::ResetTheme => ujust(&["reset-cosmic-theme", "yes"]),
            Job::ResetConfig => ujust(&["reset-cosmic-config", "yes"]),
            Job::TabletDriver(true) => ujust(&["install-opentabletdriver"]),
            Job::TabletDriver(false) => ujust(&["remove-opentabletdriver"]),
            Job::Asus => ujust(&["install-asus"]),
        }
    }

    /// Whether it asks for an administrator's password: pkexec, or an app
    /// installed for every account (a padlock in front of its button on
    /// another account, common.rs)
    pub(super) fn asks_admin(self) -> bool {
        matches!(
            self,
            Job::Nvidia | Job::DriverKey | Job::Vms(_) | Job::TabletDriver(_) | Job::Asus
        )
    }

    /// The title of its row, for the card when it does not work
    pub(super) fn title(self) -> &'static str {
        match self {
            Job::BatteryLimit(_) => "Battery charge limit",
            Job::Nvidia | Job::DriverKey => "NVIDIA graphics card",
            Job::Firmware => "Firmware settings (BIOS/UEFI)",
            Job::Fonts(_) => "Microsoft fonts",
            Job::Vms(_) => "Virtual machines",
            Job::FlatPark(_) => "FlatPark",
            Job::Dark(_) => "Dark theme",
            Job::ResetTheme => "The Sterenn OS look",
            Job::ResetConfig => "All desktop settings",
            Job::TabletDriver(_) => "OpenTabletDriver",
            Job::Asus => "ROG Control Center",
        }
    }

    /// Asked first, in a dialog over the window: what happens
    pub(super) fn question(self) -> Option<&'static str> {
        match self {
            Job::Nvidia => Some(
                "The NVIDIA edition is downloaded now and starts at the next restart. With Secure Boot on, a blue screen asks for the password sterennos once.",
            ),
            Job::Firmware => Some("The computer restarts now. Save your work first."),
            Job::Fonts(true) => Some("Microsoft’s license applies to these fonts."),
            Job::ResetConfig => Some(
                "Every desktop setting goes back to the defaults. A copy is kept in your settings folder.",
            ),
            Job::ResetTheme => {
                Some("Your colors, theme, fonts and wallpaper go back to the Sterenn OS ones.")
            }
            _ => None,
        }
    }

    /// The button that confirms the question
    pub(super) fn confirm(self) -> &'static str {
        match self {
            Job::Nvidia => "Switch",
            Job::Firmware => "Restart now",
            Job::Fonts(true) => "Accept and install",
            Job::ResetTheme => "Restore",
            _ => "Reset",
        }
    }

    /// Said when it worked (the rows show the rest)
    pub(super) fn done(self) -> Option<&'static str> {
        match self {
            Job::Nvidia => Some("The NVIDIA edition starts at the next restart."),
            Job::Fonts(true) => Some("Installed. Restart open apps to see them."),
            Job::ResetConfig => Some("Log out and back in to finish."),
            Job::ResetTheme => Some("Log out and back in to finish."),
            _ => None,
        }
    }
}
