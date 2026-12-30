// Control Center: every change a button of more.rs makes. Its command (the
// same as in a terminal), the title of its row, the question asked first
// when it cannot be undone in one click, and what is said when it worked.
// Also the lists of Install apps, applied.

use super::{TOOLS_HELPER, UPDATES_HELPER};
use crate::after_close;
use crate::apps::{self, CATEGORIES};
use crate::devtools::{self, ToolKind};
use crate::failure::{self, Outcome};
use crate::flatpaks;
use crate::i18n::tr;
use std::collections::BTreeSet;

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

    /// The same in a terminal, shown on hover with the technical details
    /// (tools_details::with_command). None when no command does just that
    pub(super) fn terminal(self) -> Option<&'static str> {
        Some(match self {
            // ujust's toggles flip, as the switches and the theme's choice do
            Job::BatteryLimit(_) => "ujust toggle-battery-limit",
            Job::FlatPark(_) => "ujust toggle-flatpark",
            Job::Dark(_) => "ujust toggle-dark-mode",
            // The same helper, through sudo (60-custom.just)
            Job::DriverKey => "ujust enroll-secure-boot-key",
            // Bluefin's recipe asks, then restarts the same way
            Job::Firmware => "ujust reboot-to-bios",
            Job::Fonts(true) => "ujust install-microsoft-fonts",
            Job::Fonts(false) => "ujust remove-microsoft-fonts",
            Job::Vms(true) => "ujust install-vms",
            Job::Vms(false) => "ujust remove-vms",
            Job::ResetTheme => "ujust reset-cosmic-theme",
            Job::ResetConfig => "ujust reset-cosmic-config",
            Job::TabletDriver(true) => "ujust install-opentabletdriver",
            Job::TabletDriver(false) => "ujust remove-opentabletdriver",
            Job::Asus => "ujust install-asus",
            // No command moves to the NVIDIA edition
            Job::Nvidia => return None,
        })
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
            Job::Dark(_) => "Theme",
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

    /// Runs its command, told of once the window is closed
    pub(super) fn runs(self) -> impl Future<Output = Outcome> {
        let (program, args) = self.command();
        let args = args.into_iter().map(str::to_owned).collect();
        let run = failure::run(program, args, None);
        after_close::told_done(tr(self.title()), self.done().map_or("", tr), run)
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

/// Installs the apps ticked and removes the ones unticked, as the first
/// steps tour installs developer tools (devtools.rs): Homebrew for the user,
/// Flatpak for everyone (flatpaks.rs). None: the password prompt was
/// dismissed. The last failure otherwise
pub(crate) async fn apply_list(
    list: usize,
    installed: BTreeSet<usize>,
    chosen: BTreeSet<usize>,
) -> Outcome {
    let (mut formulas, mut casks, mut apps) = (Vec::new(), Vec::new(), Vec::new());
    let (mut old_formulas, mut old_casks, mut old_apps) = (Vec::new(), Vec::new(), Vec::new());
    for (i, tool) in CATEGORIES[list].tools().enumerate() {
        let add = chosen.contains(&i) && !installed.contains(&i);
        // (what comes with Sterenn OS stays: its box cannot be unticked)
        let remove = !chosen.contains(&i) && installed.contains(&i) && !apps::kept(tool);
        if !add && !remove {
            continue;
        }
        match tool.kind {
            ToolKind::Formula(names) if add => formulas.extend(names),
            ToolKind::Formula(names) => old_formulas.push(names[0]),
            ToolKind::Cask(name, tap) if add => casks.push(devtools::cask_name(name, tap)),
            ToolKind::Cask(name, tap) => old_casks.push(devtools::cask_name(name, tap)),
            ToolKind::Flatpak(app) if add => apps.push(app.to_owned()),
            ToolKind::Flatpak(app) => old_apps.push(app.to_owned()),
        }
    }
    let mut result = Ok(());
    // What is still to do after each of them
    let old_flatpaks = !old_apps.is_empty();
    let flatpaks = !apps.is_empty() || old_flatpaks;
    let old_brews = !old_formulas.is_empty() || !old_casks.is_empty();
    if (!formulas.is_empty() || !casks.is_empty())
        && let install = devtools::brew_install(formulas, casks)
        && let Err(error) = after_close::step(old_brews || flatpaks, install).await
    {
        result = Err(failure::failure(&error));
    }
    if old_brews
        && let remove = devtools::brew_remove(old_formulas, old_casks)
        && let Err(error) = after_close::step(flatpaks, remove).await
    {
        result = Err(failure::failure(&error));
    }
    match after_close::step(old_flatpaks, flatpaks::install(apps)).await {
        Some(Ok(())) => {}
        Some(Err(failure)) => result = Err(failure),
        None => return None,
    }
    match flatpaks::uninstall(old_apps).await {
        Some(Ok(())) => {}
        Some(Err(failure)) => result = Err(failure),
        None => return None,
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::super::{Message, Page, State};
    use super::*;

    /// A list opened before the state is read (the quick menu opens one at
    /// start) ticks what is installed, so Apply removes nothing unasked.
    /// What was ticked by hand stays when the state is read again
    #[test]
    fn a_list_opened_early_ticks_what_is_installed() {
        let n = crate::apps::GAMES;
        let mut state = State {
            installed: vec![BTreeSet::new(); CATEGORIES.len()],
            ..Default::default()
        };
        state.installed[n] = BTreeSet::from([0, 2]);
        let (mut page, _) = Page::new();
        let _ = page.update(Message::ListOpen(Some(n)));
        let _ = page.update(Message::State(state.clone()));
        assert_eq!(page.chosen[n], state.installed[n]);
        let _ = page.update(Message::Tick(n, 1, true));
        let _ = page.update(Message::State(state));
        assert_eq!(page.chosen[n], BTreeSet::from([0, 1, 2]));
    }

    /// A state whose reading started before a job ended may still say what
    /// it was: only the one read since brings the button back
    #[test]
    fn a_button_waits_for_the_state_read_since() {
        let (mut page, _) = Page::new();
        let _ = page.update(Message::State(State::default()));
        let _ = page.update(Message::Run(Job::Fonts(true)));
        let _ = page.update(Message::Done(Job::Fonts(true), Some(Ok(()))));
        let _ = page.update(Message::State(State::default()));
        assert!(page.busy.is_some());
        let _ = page.update(Message::Reread(State::default()));
        assert!(page.busy.is_none());
    }

    #[test]
    fn a_job_run_through_ujust_shows_its_own_recipe() {
        let jobs = [true, false].into_iter().flat_map(|on| {
            [
                Job::BatteryLimit(on),
                Job::Fonts(on),
                Job::Vms(on),
                Job::FlatPark(on),
                Job::Dark(on),
                Job::TabletDriver(on),
            ]
        });
        for job in jobs.chain([Job::ResetTheme, Job::ResetConfig, Job::Asus]) {
            let (program, args) = job.command();
            assert_eq!(program, "ujust", "{job:?}");
            assert_eq!(
                job.terminal(),
                Some(format!("ujust {}", args[0]).as_str()),
                "{job:?}"
            );
        }
    }
}
