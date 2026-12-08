// Parental controls: the apps for children that a new child's account can
// come with. "Add a child account" offers them, none picked at first
// ("Choose…" opens the list). Once the account is made, those picked and not
// installed yet are installed from Flathub (sterenn-parental-helper
// install-apps, which only installs these: tests/check-helpers.sh checks
// that both lists match), and the ones picked are allowed (they are in the
// account's first rules). The child's tour shows them on its apps page
// (tour_child.rs).

use super::*;

/// The apps for children: Flathub id (also the launcher's), name, what it
/// is for. One list for every age: a parent unticks what does not fit.
pub(super) const KIDS_APPS: &[(&str, &str, &str)] = &[
    (
        "edu.mit.Scratch",
        "Scratch",
        "Games and stories made with blocks",
    ),
    (
        "org.kde.gcompris",
        "GCompris",
        "More than 100 educational activities",
    ),
    (
        "org.tuxpaint.Tuxpaint",
        "Tux Paint",
        "Drawing, with stamps and sounds",
    ),
    (
        "com.tux4kids.tuxtype",
        "Tux Typing",
        "Learning to type, as a game",
    ),
    ("com.tux4kids.tuxmath", "Tux Math", "Arithmetic, as a game"),
    (
        "net.supertuxkart.SuperTuxKart",
        "SuperTuxKart",
        "Kart racing",
    ),
];

/// Installs apps for children from Flathub, system-wide as the tour's
/// apps, through the helper: the password just typed for the account is
/// remembered a few minutes, so Flatpak does not ask for it again
pub(super) fn install_kids_apps(ids: Vec<String>) -> Task<Message> {
    let mut args = vec![HELPER.to_owned(), "install-apps".to_owned()];
    args.extend(ids.iter().cloned());
    Task::perform(failure::run("pkexec", args, None), move |result| {
        cosmic::Action::App(Message::KidsInstalled(ids.clone(), result))
    })
}

/// The apps picked that are not among those installed
fn not_installed(picked: &BTreeSet<String>, installed: &[parental_apps::App]) -> Vec<String> {
    picked
        .iter()
        .filter(|id| !installed.iter().any(|app| app.id == id.as_str()))
        .cloned()
        .collect()
}

impl App {
    /// The apps picked that are not installed yet
    pub(super) fn kids_to_install(&self) -> Vec<String> {
        not_installed(&self.kids, self.apps.as_deref().unwrap_or_default())
    }

    /// "Apps for children" on the "Add a child account" page
    pub(super) fn kids_row(&self) -> Element<'_, Message> {
        let names: Vec<&str> = KIDS_APPS
            .iter()
            .filter(|(id, ..)| self.kids.contains(*id))
            .map(|(_, name, _)| *name)
            .collect();
        let caption = if names.is_empty() {
            tr("None chosen. Scratch, GCompris, Tux Paint and others can be installed with the account.").to_owned()
        } else if self.name.trim().is_empty() {
            fill(tr("Installed and allowed: {}."), &names.join(", "))
        } else {
            tr("Installed and allowed for {name}: {apps}.")
                .replace("{name}", self.name.trim())
                .replace("{apps}", &names.join(", "))
        };
        settings::item_row(vec![
            two_lines(tr("Apps for children"), caption),
            widget::button::standard(tr("Choose…"))
                .on_press_maybe((!self.busy).then_some(Message::KidsChoose(true)))
                .into(),
        ])
        .spacing(theme::spacing().space_s)
        .into()
    }

    /// The list of the apps for children, to pick them (a dialog over the
    /// page)
    pub(super) fn kids_dialog(&self) -> Element<'_, Message> {
        let list = KIDS_APPS.iter().fold(
            widget::column::with_capacity(KIDS_APPS.len()).spacing(theme::spacing().space_s),
            |list, (id, name, caption)| {
                let id = (*id).to_owned();
                let picked = self.kids.contains(&id);
                list.push(style::switch_row(
                    widget::row::with_capacity(2)
                        .spacing(theme::spacing().space_s)
                        .align_y(Alignment::Center)
                        .push(two_lines(*name, tr(caption).to_owned()))
                        .push({
                            let id = id.clone();
                            widget::checkbox(picked)
                                .on_toggle(move |on| Message::Kid(id.clone(), on))
                        }),
                    *name,
                    Some(Message::Kid(id, !picked)),
                ))
            },
        );
        widget::dialog()
            .title(tr("Apps for children"))
            .body(tr(
                "Free apps from the app store (Flathub). Those you tick are installed with the account and allowed for the child.",
            ))
            .control(list)
            .primary_action(
                widget::button::suggested(tr("Done")).on_press(Message::KidsChoose(false)),
            )
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every app for children, picked
    fn all_kids_apps() -> BTreeSet<String> {
        KIDS_APPS.iter().map(|(id, ..)| (*id).to_owned()).collect()
    }

    #[test]
    fn only_the_apps_not_there_yet_are_installed() {
        let scratch = parental_apps::App {
            id: "edu.mit.Scratch".to_owned(),
            name: "Scratch".to_owned(),
            comment: String::new(),
            icon: String::new(),
            flatpak: Some("edu.mit.Scratch".to_owned()),
            program: None,
            categories: Vec::new(),
        };
        let mut picked = all_kids_apps();
        assert_eq!(picked.len(), KIDS_APPS.len());
        assert_eq!(not_installed(&picked, &[]).len(), KIDS_APPS.len());
        let installed = [scratch];
        let left = not_installed(&picked, &installed);
        assert_eq!(left.len(), KIDS_APPS.len() - 1);
        assert!(!left.contains(&installed[0].id));
        // Unticked: not installed either
        picked.remove("org.kde.gcompris");
        assert!(!not_installed(&picked, &[]).contains(&"org.kde.gcompris".to_owned()));
    }

    #[test]
    fn the_apps_for_school_at_first_are_among_them() {
        // (but the office suite, which is not an app for children)
        for id in parental_rules::SCHOOL_APPS {
            assert!(
                *id == "org.libreoffice.LibreOffice" || all_kids_apps().contains(*id),
                "{id}"
            );
        }
    }
}
