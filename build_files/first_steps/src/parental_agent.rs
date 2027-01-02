// Parental controls, in a child's session: the agent that warns before the
// session closes (or before only the apps for school stay open, or before
// the screen time is up with only a warning), tells the service which app
// is in front, takes away the Flatpak sources of the child's own, and links
// the browsers to their rules (parental_browsers.rs). In a parent's session,
// it tells the children's requests (parental_agent_asks.rs).

use super::*;

/// The app id in front, for the service (parental_rules::FOCUS). None: the
/// file goes (a new file, renamed over the old one, so that the service
/// never reads half of it)
pub(super) fn write_focus(path: &Path, app: Option<&str>) {
    let Some(app) = app.and_then(parental_rules::clean_app_id) else {
        let _ = std::fs::remove_file(path);
        return;
    };
    let Some(dir) = path.parent() else {
        return;
    };
    let new = dir.join(".parental-focus.new");
    let done = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&new, app))
        .and_then(|()| std::fs::rename(&new, path));
    if let Err(error) = done {
        eprintln!("Could not write {}: {error}", path.display());
    }
}

/// Runs for the whole session of an account with rules: warns 10, 5 and 1
/// minutes before the session closes (the service closes it). Granting more
/// time takes the warning on screen away, and the warnings come again
/// before the new end.
pub(super) fn agent() {
    let user = session_user();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    // Administrators cannot have rules (see sterenn-parental-helper)
    let groups = std::process::Command::new("id")
        .arg("-nG")
        .output()
        .map(|output| String::from_utf8_lossy(&output.stdout).into_owned())
        .unwrap_or_default();
    if groups.split_whitespace().any(|group| group == "wheel") {
        more_time_launcher(false);
        parental_browsers::link(&home, false);
        parental_agent_asks::parent();
        return;
    }
    let mut warned: BTreeSet<u64> = BTreeSet::new();
    // Told that only the apps for school stay open, or that the session
    // stays open with only a warning (the time is up)
    let mut told_school = false;
    let mut told_over = false;
    let mut told_rules = false;
    let mut launcher = None;
    let applications = home.join(".local/share/applications");
    let lang = i18n::locale();
    let mut hidden: Option<Option<BTreeSet<String>>> = None;
    let mut rounds: u32 = 0;
    // The application in front, for the parent's "Most used apps":
    // only once the account has rules
    let mut focus: Option<parental_focus::Focus> = None;
    let focus_file = home.join(parental_rules::FOCUS);
    let sources = home.join(".local/share/flatpak/repo/config");
    let mut sources_seen = None;
    loop {
        // Rules can be added or removed while the session runs. With what a
        // parent allowed today
        let rules =
            Rules::load(&user).map(|rules| parental_requests::with_grants_now(&user, rules));
        if rules.is_some() && focus.is_none() {
            let watched = parental_focus::Focus::default();
            let shared = watched.clone();
            std::thread::spawn(move || parental_focus::watch(shared));
            focus = Some(watched);
            // What the service refuses, with "Ask a parent"
            let child = user.clone();
            std::thread::spawn(move || parental_agent_asks::child(&child));
        }
        let active = focus
            .as_ref()
            .filter(|_| rules.is_some())
            .and_then(|focus| focus.lock().ok().and_then(|focus| focus.clone()));
        write_focus(&focus_file, active.as_deref());
        let now = rules.as_ref().and_then(|_| Now::read());
        let verdict = rules.as_ref().zip(now.as_ref()).map(|(rules, now)| {
            let extra = parental_rules::load_extra(&user);
            parental_rules::verdict(rules, parental_rules::used_now(&user, now), &extra, now)
        });
        let school = verdict.as_ref().is_some_and(|verdict| verdict.school);
        // The applications not allowed, hidden (again every minute: some
        // may have been installed). The time up, all but those for school
        let allowed = rules
            .as_ref()
            .map(|r| if school { r.for_school() } else { r.clone() })
            .filter(|r| r.apps_enabled)
            .map(|r| r.allowed_apps);
        if hidden.as_ref() != Some(&allowed) || (allowed.is_some() && rounds.is_multiple_of(6)) {
            // With the Flatpaks installed for the child alone (never
            // allowed: the parent's list only has the system's)
            let mut dirs: Vec<PathBuf> =
                parental_apps::APP_DIRS.iter().map(PathBuf::from).collect();
            dirs.insert(
                0,
                home.join(".local/share/flatpak/exports/share/applications"),
            );
            let hidden_apps = parental_apps::hide(
                &applications,
                &parental_apps::installed_in(&dirs, &lang),
                allowed.as_ref(),
            );
            // ... and out of its dock (pinned, a blank icon)
            parental_dock::follow(&hidden_apps);
            hidden = Some(allowed);
        }
        // The browsers' rules, where their Flatpaks look for them
        parental_browsers::link(
            &home,
            rules.as_ref().is_some_and(Rules::blocks_browser_vpns),
        );
        if rules.is_some() {
            remove_own_sources(&sources, &mut sources_seen);
        }
        parental_told::follow(rules.is_some(), &mut told_rules);
        rounds = rounds.wrapping_add(1);
        let limited = rules.as_ref().is_some_and(|rules| rules.limit_enabled);
        if launcher != Some(limited) {
            more_time_launcher(limited);
            launcher = Some(limited);
        }
        if let (Some(rules), Some(now), Some(verdict)) = (rules, now, verdict) {
            // The time just ran out: what stays open, and until when
            let end_at = |remaining: u64| parental_rules::clock(now.minute_in(remaining));
            if school && !told_school {
                told_school = true;
                let lang = i18n::locale();
                let kept = rules.school_apps_kept();
                let names: Vec<String> = parental_apps::installed(&lang)
                    .into_iter()
                    .filter(|app| kept.contains(&app.id))
                    .map(|app| app.name)
                    .collect();
                notify(
                    tr("Your screen time is over").to_owned(),
                    school_body(&names, verdict.remaining.map(end_at)),
                );
            } else if !school && told_school {
                // More time given: that warning no longer holds
                told_school = false;
                close_warning();
            }
            if verdict.over && !told_over {
                told_over = true;
                notify(
                    tr("Your screen time is over").to_owned(),
                    tr("Your session stays open. The extra time is noted in the history.")
                        .to_owned(),
                );
            } else if !verdict.over && told_over {
                // Back under the limit (more time given): it goes too
                told_over = false;
                close_warning();
            }
            if let Some(remaining) = verdict.remaining.filter(|r| *r > 0) {
                // More time given: warn again before the new end, and the
                // warning on screen, with the old end, goes
                if more_time_given(&mut warned, remaining) {
                    close_warning();
                }
                let due: Vec<u64> = WARNINGS
                    .iter()
                    .copied()
                    .filter(|threshold| remaining <= *threshold && !warned.contains(threshold))
                    .collect();
                if !due.is_empty() {
                    warned.extend(due);
                    // As the panel's popup says it: "5 min left"
                    let title = fill(tr("{} left"), &duration(remaining.div_ceil(60) * 60));
                    let body = if verdict.school_next {
                        fill(
                            tr(
                                "At {}, only the apps for school stay open. Save your work in the others.",
                            ),
                            &end_at(remaining),
                        )
                    } else if verdict.warn_next {
                        fill(
                            tr("Your screen time ends at {}. Your session stays open."),
                            &end_at(remaining),
                        )
                    } else {
                        fill(
                            tr("Your session closes at {}. Save your work."),
                            &end_at(remaining),
                        )
                    };
                    notify(title, body);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
}

/// The Flatpak sources of the child's own installation (COSMIC Store's
/// sources for this account, a .flatpakref), taken away: installing asks a
/// parent, as for the system's. Again whenever their set-up changes.
fn remove_own_sources(config: &Path, seen: &mut Option<std::time::SystemTime>) {
    let changed = std::fs::metadata(config)
        .and_then(|meta| meta.modified())
        .ok();
    if changed.is_none() || changed == *seen {
        return;
    }
    *seen = changed;
    let Ok(output) = host::program("flatpak")
        .args(["remotes", "--user", "--columns=name"])
        .output()
    else {
        return;
    };
    for name in String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        let removed = host::program("flatpak")
            .args(["remote-delete", "--user", "--force", "--", name])
            .status()
            .is_ok_and(|status| status.success());
        if !removed {
            eprintln!("Could not remove the Flatpak source {name} of this account");
        }
    }
}

/// The child's "Ask for more time" launcher, in its applications: present
/// while its screen time is limited, so that it can ask at any time, not only
/// from a warning
pub(super) fn more_time_launcher(show: bool) {
    let Some(home) = host::env("HOME") else {
        return;
    };
    let path = Path::new(&home).join(format!(".local/share/applications/{MORE_TIME_ID}.desktop"));
    if !show {
        let _ = std::fs::remove_file(&path);
        return;
    }
    let entry = format!(
        "[Desktop Entry]\nType=Application\nName={}\nComment={}\nIcon={ICON}\nExec=/usr/libexec/sterenn-parental-controls --more-time\nCategories=Utility;\nTerminal=false\n",
        tr("Ask for more time"),
        if parental_code::has_code() {
            tr("A parent confirms with the parental code or their password.")
        } else {
            tr("A parent confirms with their password.")
        },
    );
    if std::fs::read_to_string(&path).ok().as_deref() == Some(entry.as_str()) {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(error) = sterenn_apps::system::write_whole(&path, entry) {
        eprintln!("{}: {error}", path.display());
    }
}

/// What the child is told when the time is up and the apps for school stay
/// open: which ones, until when (bedtime, None: the rest of the day)
pub(super) fn school_body(names: &[String], until: Option<String>) -> String {
    let close = tr("The other apps close in 1 minute.");
    let Some((last, first)) = names.split_last() else {
        return tr("Your apps close in 1 minute.").to_owned();
    };
    let apps = if first.is_empty() {
        last.clone()
    } else {
        tr("{first} and {last}")
            .replace("{first}", &first.join(", "))
            .replace("{last}", last)
    };
    let can = match until {
        Some(until) => tr("You can still use {apps} until {time}.")
            .replace("{apps}", &apps)
            .replace("{time}", &until),
        None => fill(tr("You can still use {}."), &apps),
    };
    format!("{can} {close}")
}

/// A notification with an "Ask for more time" button, which opens the
/// window where a parent gives it
pub(super) fn notify(title: String, body: String) {
    show(
        &SHOWN,
        Shown {
            title,
            body,
            urgent: true,
            stays: true,
        },
        Some(Button {
            label: tr("Ask for more time").to_owned(),
            args: vec!["--more-time".to_owned()],
            input: String::new(),
        }),
    );
}

/// A notification's words, and how it shows: critical, and until the
/// person closes it (without a time, the COSMIC notifications take 3
/// seconds, even a critical one)
pub(super) struct Shown {
    pub(super) title: String,
    pub(super) body: String,
    pub(super) urgent: bool,
    pub(super) stays: bool,
}

/// A notification's button: its words, and this program's arguments for
/// the window it opens
pub(super) struct Button {
    pub(super) label: String,
    pub(super) args: Vec<String>,
    /// What the window reads on its standard input: every account can read
    /// a program's arguments
    pub(super) input: String,
}

/// The notification shown in one place: its id, and the program waiting on
/// it (notice.rs)
pub(super) type Slot = std::sync::Mutex<(Option<u32>, Option<u32>)>;

/// Shows a notification in its slot: it replaces the one shown there in
/// place (no pile of them), and the program waiting for a click on the old
/// one is stopped
pub(super) fn show(slot: &'static Slot, shown: Shown, button: Option<Button>) {
    let (id, waiting) = {
        let shown = slot.lock().unwrap_or_else(|e| e.into_inner());
        *shown
    };
    if let Some(pid) = waiting {
        let _ = host::program("kill").arg(pid.to_string()).status();
    }
    let replace = id.map(|id| id.to_string());
    // (made here: the thread below starts them)
    let mut notify = host::program(notice::PROGRAM);
    let mut window = sterenn_apps::this_app(host::program("/proc/self/exe"));
    let mut installed = host::program("/usr/libexec/sterenn-parental-controls");
    // COSMIC draws no button: a click anywhere on the notification counts as
    // one on the first, whose words are its last line, as a link
    let body = button.as_ref().map_or(shown.body.clone(), |button| {
        format!("{}\n<a>{}</a>", shown.body, button.label)
    });
    std::thread::spawn(move || {
        use std::io::{BufRead, Write};
        let action = button
            .as_ref()
            .map(|button| format!("open={}", button.label));
        let mut args = vec![
            "--app-name",
            tr("Parental controls"),
            "--icon",
            ICON,
            "--urgency",
            if shown.urgent { "critical" } else { "normal" },
            "--print-id",
            "--wait",
        ];
        if shown.stays {
            args.extend(["--expire-time", "0"]);
        }
        if let Some(action) = &action {
            args.extend(["--action", action]);
        }
        if let Some(replace) = &replace {
            args.extend(["--replace-id", replace]);
        }
        notify.args(&args).stdout(std::process::Stdio::piped());
        let mut child = match notice::start(&mut notify, &shown.title, &body) {
            Ok(child) => child,
            Err(error) => {
                eprintln!("{}: {error}", notice::PROGRAM);
                return;
            }
        };
        let pid = child.id();
        // First line: the notification's id, then the action clicked
        let said = child.stdout.take().map(std::io::BufReader::new);
        let mut lines = said.into_iter().flat_map(BufRead::lines);
        let id = lines
            .next()
            .and_then(Result::ok)
            .and_then(|line| line.trim().parse().ok());
        *slot.lock().unwrap_or_else(|e| e.into_inner()) = (id, Some(pid));
        let clicked = lines.next().and_then(Result::ok).unwrap_or_default();
        let _ = child.wait();
        {
            let mut shown = slot.lock().unwrap_or_else(|e| e.into_inner());
            if shown.1 == Some(pid) {
                shown.1 = None;
            }
        }
        if let Some(button) = button.filter(|_| clicked.trim() == "open") {
            let opened = window
                .args(&button.args)
                .stdin(std::process::Stdio::piped())
                .spawn()
                .or_else(|_| {
                    installed
                        .args(&button.args)
                        .stdin(std::process::Stdio::piped())
                        .spawn()
                });
            match opened {
                Ok(mut window) => {
                    if let Some(mut input) = window.stdin.take() {
                        // (one that ended already has said why)
                        let _ = input.write_all(button.input.as_bytes());
                    }
                }
                Err(error) => eprintln!("Could not open the window: {error}"),
            }
        }
    });
}

/// Forgets the warnings that came before the end moved later (more time
/// given). True when there were some
fn more_time_given(warned: &mut BTreeSet<u64>, remaining: u64) -> bool {
    let before = warned.len();
    warned.retain(|threshold| remaining <= threshold + 30);
    warned.len() < before
}

/// Closes the warning shown, if any (the program waiting on it then ends by
/// itself)
fn close_warning() {
    let id = SHOWN.lock().unwrap_or_else(|e| e.into_inner()).0.take();
    let Some(id) = id else {
        return;
    };
    let closed = host::program("busctl")
        .args([
            "--user",
            "call",
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "CloseNotification",
            "u",
            &id.to_string(),
        ])
        .stdout(std::process::Stdio::null())
        .status();
    if !closed.is_ok_and(|status| status.success()) {
        eprintln!("Could not close the warning {id}");
    }
}

/// The warning notification shown
pub(super) static SHOWN: Slot = Slot::new((None, None));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_child_is_told_which_apps_stay() {
        let names = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(school_body(&[], None), "Your apps close in 1 minute.");
        assert_eq!(
            school_body(&names(&["GCompris"]), None),
            "You can still use GCompris. The other apps close in 1 minute."
        );
        assert_eq!(
            school_body(
                &names(&["LibreOffice", "GCompris", "Scratch"]),
                Some("20:30".to_owned())
            ),
            "You can still use LibreOffice, GCompris and Scratch until 20:30. The other apps close in 1 minute."
        );
    }

    #[test]
    fn more_time_takes_back_the_warnings_before_the_new_end() {
        let mut warned: BTreeSet<u64> = [600, 300].into();
        // The minutes go by: nothing to take back
        assert!(!more_time_given(&mut warned, 250));
        assert_eq!(warned, [600, 300].into());
        // 15 minutes given with 4 left: both warnings come again
        assert!(more_time_given(&mut warned, 19 * 60));
        assert!(warned.is_empty());
        assert!(!more_time_given(&mut warned, 19 * 60));
        // 3 minutes given with 5 left: the 10 minutes one stays
        let mut warned: BTreeSet<u64> = [600, 300].into();
        assert!(more_time_given(&mut warned, 8 * 60));
        assert_eq!(warned, [600].into());
    }

    /// The host's calls once `count` have come (a notification is shown
    /// from a thread of its own)
    fn calls_soon(host: &host::Host, count: usize) -> Vec<String> {
        for _ in 0..500 {
            if host.calls().len() >= count {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        host.calls()
    }

    #[test]
    fn a_notification_and_its_button() {
        static TOLD: Slot = Slot::new((None, None));
        let host = host::Host::new("agent-notify");
        host.program("sterenn-notify", "cat > \"$ROOT/words\"; echo 7; echo open");
        host.program("exe", "");
        notify_in(&TOLD, "Time is up", "Ask a parent");
        let calls = calls_soon(&host, 2);
        assert_eq!(
            calls[0],
            "sterenn-notify --app-name Parental controls --icon sterenn-parental-controls \
             --urgency critical --print-id --wait --expire-time 0 \
             --action open=Ask for more time"
        );
        assert_eq!(
            std::fs::read_to_string(host.path("/words")).unwrap(),
            "Time is up\nAsk a parent\n<a>Ask for more time</a>"
        );
        assert_eq!(calls[1], "exe --more-time");
        // The next one replaces it. The installed program when this one
        // cannot be started again
        std::fs::remove_file(host.path("/bin/exe")).unwrap();
        host.program("sterenn-parental-controls", "");
        notify_in(&TOLD, "Time is up", "Again");
        let calls = calls_soon(&host, 4);
        assert!(calls[2].contains("--replace-id 7"), "{calls:?}");
        assert_eq!(calls[3], "sterenn-parental-controls --more-time");
        // One still waiting for a click is stopped first
        host.program("sterenn-notify", "echo 8; sleep 1");
        host.program("kill", "");
        notify_in(&TOLD, "Time is up", "Waiting");
        host::wait_for("the notice", || TOLD.lock().unwrap().1.is_some());
        let pid = TOLD.lock().unwrap().1.unwrap();
        host.program("sterenn-notify", "");
        notify_in(&TOLD, "Time is up", "Last");
        assert!(calls_soon(&host, 7).contains(&format!("kill {pid}")));
    }

    /// notify(), in a slot of the test's own
    fn notify_in(slot: &'static Slot, title: &str, body: &str) {
        show(
            slot,
            Shown {
                title: title.to_owned(),
                body: body.to_owned(),
                urgent: true,
                stays: true,
            },
            Some(Button {
                label: "Ask for more time".to_owned(),
                args: vec!["--more-time".to_owned()],
                input: String::new(),
            }),
        );
    }

    #[test]
    fn closes_the_warning_shown() {
        let host = host::Host::new("agent-close");
        host.program("busctl", "");
        close_warning();
        assert!(host.calls().is_empty());
        SHOWN.lock().unwrap().0 = Some(9);
        close_warning();
        assert_eq!(
            host.calls(),
            [
                "busctl --user call org.freedesktop.Notifications /org/freedesktop/Notifications \
              org.freedesktop.Notifications CloseNotification u 9"
            ]
        );
        assert_eq!(SHOWN.lock().unwrap().0, None);
    }

    #[test]
    fn takes_the_child_s_own_sources_away() {
        let host = host::Host::new("agent-sources");
        host.program(
            "flatpak",
            r#"case "$1" in
  remotes) printf 'flathub\n\nmine\n' ;;
  remote-delete) [ "$5" != mine ] ;;
esac"#,
        );
        let config = host.write("/home/lea/.local/share/flatpak/repo/config", "");
        let mut seen = None;
        remove_own_sources(&host.path("/nowhere"), &mut seen);
        assert!(host.calls().is_empty());
        remove_own_sources(&config, &mut seen);
        assert_eq!(
            host.calls(),
            [
                "flatpak remotes --user --columns=name",
                "flatpak remote-delete --user --force -- flathub",
                "flatpak remote-delete --user --force -- mine",
            ]
        );
        // Again only when their set-up changes
        remove_own_sources(&config, &mut seen);
        assert_eq!(host.calls().len(), 3);
    }

    #[test]
    fn the_launcher_to_ask_for_more_time() {
        let host = host::Host::new("agent-launcher");
        more_time_launcher(true);
        host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
        let path = format!("/home/lea/.local/share/applications/{MORE_TIME_ID}.desktop");
        more_time_launcher(true);
        let entry = std::fs::read_to_string(host.path(&path)).unwrap();
        assert!(entry.contains("Exec=/usr/libexec/sterenn-parental-controls --more-time"));
        assert!(entry.contains("Comment=A parent confirms with their password."));
        more_time_launcher(true);
        let code = parental_code::hash_path();
        std::fs::create_dir_all(code.parent().unwrap()).unwrap();
        std::fs::write(code, "").unwrap();
        more_time_launcher(true);
        let entry = std::fs::read_to_string(host.path(&path)).unwrap();
        assert!(entry.contains("with the parental code or their password."));
        more_time_launcher(false);
        assert!(!host.exists(&path));
    }

    #[test]
    fn the_app_in_front_is_written_for_the_service() {
        let dir = std::env::temp_dir().join(format!("sterenn-focus-{}", std::process::id()));
        let path = dir.join("parental-focus");
        write_focus(&path, Some("org.mozilla.firefox"));
        assert_eq!(
            std::fs::read_to_string(&path).ok().as_deref(),
            Some("org.mozilla.firefox")
        );
        // Not an app id: nothing in front, as with no window
        write_focus(&path, Some("../../etc/passwd"));
        assert!(!path.exists());
        write_focus(&path, Some("org.mozilla.firefox"));
        write_focus(&path, None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
