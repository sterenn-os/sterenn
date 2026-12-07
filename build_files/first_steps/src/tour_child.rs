// The first steps tour of a child: an account with parental controls rules
// gets three short pages, said to the child, in place of the adults' five
// (where one comes from, apps to install, the computer's settings: nothing
// a child can or should do). Its picture and wallpaper, the rules its
// parents set (only those turned on), and the apps it can use.

use super::*;
use sterenn_apps::parental_apps;
use sterenn_apps::parental_rules::{self, Now, Rules, Usage};

/// The child whose tour this is
#[derive(Clone, Debug)]
pub(super) struct Child {
    /// Its first name ("Welcome, Léa")
    pub(super) name: String,
    pub(super) rules: Rules,
    /// Seconds of screen time left today (None: no limit today)
    pub(super) left_today: Option<u64>,
    /// The apps of the last page
    pub(super) apps: Vec<ChildApp>,
    /// The names of the apps for school that stay open once the time is up
    /// (Rules::school_enabled)
    pub(super) school_apps: Vec<String>,
    /// One bar at the bottom of the screen, where the time left and the
    /// app library then are, rather than the panel at the top
    pub(super) bottom_bar: bool,
}

/// An app of the child's last page
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChildApp {
    /// Launcher id (org.mozilla.firefox)
    pub(super) id: String,
    /// Its name, in the session's language
    pub(super) name: String,
    pub(super) icon: String,
    /// What it is for, in a child's words
    pub(super) caption: &'static str,
}

/// The apps the last page shows: those of this list that are installed and
/// that the child may use, in this order (the everyday ones, then what
/// Sterenn OS offers children), each with what it is for. At most
/// APPS_SHOWN, so that the page never scrolls.
const APPS: &[(&str, &str)] = &[
    ("org.mozilla.firefox", "Go on the internet"),
    ("com.system76.CosmicFiles", "Your documents and pictures"),
    ("edu.mit.Scratch", "Make your own games"),
    ("org.kde.gcompris", "Play to learn"),
    ("org.tuxpaint.Tuxpaint", "Draw"),
    ("org.libreoffice.LibreOffice", "Write, calculate, present"),
    ("com.tux4kids.tuxtype", "Learn to type"),
    ("com.tux4kids.tuxmath", "Play with numbers"),
    ("net.supertuxkart.SuperTuxKart", "Race with Tux"),
    ("org.kiwix.desktop", "An encyclopedia without internet"),
    ("org.stellarium.Stellarium", "Look at the stars"),
    (
        "com.github.PintaProject.Pinta",
        "Draw and touch up pictures",
    ),
    ("org.gnome.Snapshot", "Take pictures"),
    ("org.gnome.Calculator", "Calculate"),
];
/// Three lines of two
const APPS_SHOWN: usize = 6;

/// The picture and wallpaper sizes of the child's first page: bigger than
/// the adults', which share their page with the theme and the layout.
/// 9 pictures and 6 wallpapers fill a line (9 x 56 + 8 gaps = 6 x 92 + 5
/// gaps, the gaps 16 wide).
pub(super) const CHILD_AVATAR: u16 = 56;

const WELCOME: &str = "Welcome, {}";
const LIMIT_SAME: &str = "{} a day";
const LIMIT_WEEKEND: &str = "{} a day, {} at the weekend";
const LIMIT_RANGE: &str = "Between {} and {} a day";
const LIMIT_CAPTION: &str = "Only the time spent in front of the screen counts.";
const LEFT_TODAY: &str = "Today, you have {} left.";
const DISC_TOP: &str = "The disc at the top of the screen";
const DISC_BOTTOM: &str = "The disc at the bottom of the screen";
const DISC_CAPTION: &str =
    "It empties during the day. Click it to see how much time you have left.";
const SCHOOL_UNTIL_BEDTIME: &str = "Then, for school, you can still use {} until bedtime.";
const SCHOOL_DAY: &str = "Then, for school, you can still use {}.";
const WARN_UNTIL_BEDTIME: &str =
    "Then, your session stays open until bedtime, and your parents see the extra time.";
const WARN_DAY: &str = "Then, your session stays open, and your parents see the extra time.";
const AND: &str = "{first} and {last}";
const BEDTIME: &str = "No computer from {} to {}";
const BEDTIME_CAPTION: &str = "Your session closes by itself. Remember to save your work before.";
const BEDTIME_WEEKEND: &str = "On Friday and Saturday evenings, from {}.";
const BEDTIME_SCHOOL_ONLY: &str = "Not on Friday and Saturday evenings.";
const BEDTIME_WEEKEND_ONLY: &str = "Only on Friday and Saturday evenings.";
const WARNED: &str = "You are warned before the end";
const WARNED_CAPTION: &str = "10, 5 and 1 minute before.";
const MORE_TIME: &str = "Need more time?";
const MORE_TIME_CAPTION: &str = "Ask a parent: they confirm with their password.";
const MORE_TIME_CODE_CAPTION: &str =
    "Ask a parent: they confirm with the parental code or their password.";
const SEE_HOW: &str = "See how";
const WEB: &str = "Protected internet";
const WEB_CAPTION: &str = "Some sites do not open. A useful site is blocked? Tell a parent.";
const WEB_ONLY_CAPTION: &str =
    "Only the sites your parents chose open. You need another one? Tell a parent.";
const MISSING_ALLOW: &str = "One is missing? Ask a parent: they allow it in Parental controls.";
const MISSING_INSTALL: &str = "One is missing? Ask a parent: they can install it.";
// ({}: the app library's button, drawn as the panel shows it)
const LIBRARY_TOP: &str = "To see them all, click {} at the top of the screen.";
const LIBRARY_BOTTOM: &str = "To see them all, click {} at the bottom of the screen.";

/// The texts of the child's tour that are not in a page's title,
/// description or note, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "Your own picture",
    "Your wallpaper",
    LIMIT_SAME,
    LIMIT_WEEKEND,
    LIMIT_RANGE,
    LIMIT_CAPTION,
    LEFT_TODAY,
    DISC_TOP,
    DISC_BOTTOM,
    DISC_CAPTION,
    SCHOOL_UNTIL_BEDTIME,
    SCHOOL_DAY,
    WARN_UNTIL_BEDTIME,
    WARN_DAY,
    AND,
    BEDTIME,
    BEDTIME_CAPTION,
    BEDTIME_WEEKEND,
    BEDTIME_SCHOOL_ONLY,
    BEDTIME_WEEKEND_ONLY,
    WARNED,
    WARNED_CAPTION,
    MORE_TIME,
    MORE_TIME_CAPTION,
    MORE_TIME_CODE_CAPTION,
    SEE_HOW,
    WEB,
    WEB_CAPTION,
    WEB_ONLY_CAPTION,
    MISSING_ALLOW,
    MISSING_INSTALL,
    LIBRARY_TOP,
    LIBRARY_BOTTOM,
    "{h} h {m} min",
    "{h} h",
    "{m} min",
];

/// What the apps are for: the captions of APPS, for the translation check
pub(super) fn app_captions() -> impl Iterator<Item = &'static str> {
    APPS.iter().map(|(_, caption)| *caption)
}

impl Child {
    /// The child of this session, when its account has rules
    pub(super) fn load() -> Option<Child> {
        // (An administrator has none: sterenn-parental-helper refuses them)
        if system::is_admin() {
            return None;
        }
        let user = std::env::var("USER").ok()?;
        let rules = Rules::load(&user)?;
        let left_today = Now::read().and_then(|now| {
            let used = Usage::load(&user).used_today(&now);
            let extra = parental_rules::load_extra(&user);
            parental_rules::verdict(&rules, used, &extra, &now)
                .allowed_today
                .map(|allowed| allowed.saturating_sub(used))
        });
        let lang = i18n::locale();
        let installed = parental_apps::installed(&lang);
        let apps = apps_shown(&installed, &rules);
        let kept = rules.school_apps_kept();
        let school_apps = installed
            .into_iter()
            .filter(|app| rules.school_enabled && kept.contains(&app.id))
            .map(|app| app.name)
            .collect();
        Some(Child {
            name: system::own_first_name(),
            rules,
            left_today,
            apps,
            school_apps,
            bottom_bar: layout::bottom_bar(),
        })
    }

    /// A child with every rule on, for the translation check: every page,
    /// every row
    pub(super) fn sample() -> Child {
        Child {
            name: String::new(),
            rules: Rules::default(),
            left_today: None,
            apps: Vec::new(),
            school_apps: Vec::new(),
            bottom_bar: false,
        }
    }

    /// The first page's title
    pub(super) fn welcome(&self) -> String {
        fill(tr(WELCOME), &self.name)
    }
}

/// The apps of the last page: those of APPS that are installed, and allowed
/// when a parent chose the child's applications
fn apps_shown(installed: &[parental_apps::App], rules: &Rules) -> Vec<ChildApp> {
    APPS.iter()
        .filter_map(|(id, caption)| {
            let app = installed.iter().find(|app| app.id == *id)?;
            (!rules.apps_enabled || rules.allowed_apps.contains(&app.id)).then(|| ChildApp {
                id: app.id.clone(),
                name: app.name.clone(),
                icon: app.icon.clone(),
                caption,
            })
        })
        .take(APPS_SHOWN)
        .collect()
}

/// The launcher (.desktop file) of an app, where the system keeps them
pub(super) fn launcher(id: &str) -> Option<PathBuf> {
    parental_apps::APP_DIRS
        .iter()
        .map(|dir| Path::new(dir).join(format!("{id}.desktop")))
        .find(|path| path.is_file())
}

/// "1 h 20 min", "2 h", "25 min"
fn duration(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60);
    let (h, m) = (minutes / 60, minutes % 60);
    match (h, m) {
        (0, _) => tr("{m} min").replace("{m}", &m.to_string()),
        (_, 0) => tr("{h} h").replace("{h}", &h.to_string()),
        // (two digits after the hours: "1 h 05")
        _ => tr("{h} h {m} min")
            .replace("{h}", &h.to_string())
            .replace("{m}", &format!("{m:02}")),
    }
}

/// A rule said to the child: the icon of its row, a title, a caption, and
/// whether the row has the button that shows how to ask for more time
#[derive(Debug, PartialEq)]
pub(super) struct RuleRow {
    pub(super) icon: &'static str,
    pub(super) title: String,
    pub(super) caption: String,
    pub(super) more_time: bool,
}

/// The rules a parent turned on, as rows; none: the tour has no rules page
pub(super) fn rule_rows(child: &Child) -> Vec<RuleRow> {
    let rules = &child.rules;
    let minutes = |minutes: u32| duration(u64::from(minutes) * 60);
    let bedtime = rules.has_bedtime();
    let mut rows = Vec::new();
    if rules.limit_enabled {
        // The same every day, Monday to Friday and the weekend, or from the
        // least to the most
        let limits = rules.limits;
        let (weekdays, weekend) = (limits[0], limits[5]);
        let (least, most) = (
            limits.iter().min().copied().unwrap_or(weekdays),
            limits.iter().max().copied().unwrap_or(weekdays),
        );
        let title = if least == most {
            fill(tr(LIMIT_SAME), &minutes(weekdays))
        } else if limits[..5].iter().all(|m| *m == weekdays) && limits[6] == weekend {
            fill(
                &fill(tr(LIMIT_WEEKEND), &minutes(weekdays)),
                &minutes(weekend),
            )
        } else {
            fill(&fill(tr(LIMIT_RANGE), &minutes(least)), &minutes(most))
        };
        let mut caption = tr(LIMIT_CAPTION).to_owned();
        if let Some(left) = child.left_today.filter(|left| *left > 0) {
            caption.push(' ');
            caption.push_str(&fill(tr(LEFT_TODAY), &duration(left)));
        }
        // Then the apps for school, when a parent keeps them
        if let Some((last, first)) = child.school_apps.split_last() {
            let apps = if first.is_empty() {
                last.clone()
            } else {
                tr(AND)
                    .replace("{first}", &first.join(", "))
                    .replace("{last}", last)
            };
            let then = if bedtime {
                tr(SCHOOL_UNTIL_BEDTIME)
            } else {
                tr(SCHOOL_DAY)
            };
            caption.push(' ');
            caption.push_str(&fill(then, &apps));
        }
        // Or only a warning, when a parent chose it
        if rules.warn_only {
            let warn = if bedtime {
                WARN_UNTIL_BEDTIME
            } else {
                WARN_DAY
            };
            caption.push(' ');
            caption.push_str(tr(warn));
        }
        rows.push(RuleRow {
            icon: "sterenn-tour-time",
            title,
            caption,
            more_time: false,
        });
        // Where that time shows all day: the panel's disc
        // (parental_panel.rs)
        rows.push(RuleRow {
            icon: "sterenn-tour-disc",
            title: tr(if child.bottom_bar {
                DISC_BOTTOM
            } else {
                DISC_TOP
            })
            .to_owned(),
            caption: tr(DISC_CAPTION).to_owned(),
            more_time: false,
        });
    }
    // School nights (Sunday to Thursday) and Friday and Saturday evenings
    let nights = match (rules.bedtime_tonight(1), rules.bedtime_tonight(5)) {
        (Some(school), Some(weekend)) if school == weekend => Some((school, None)),
        (Some(school), Some(weekend)) => Some((
            school,
            Some(fill(tr(BEDTIME_WEEKEND), &parental_rules::clock(weekend))),
        )),
        (Some(school), None) => Some((school, Some(tr(BEDTIME_SCHOOL_ONLY).to_owned()))),
        (None, Some(weekend)) => Some((weekend, Some(tr(BEDTIME_WEEKEND_ONLY).to_owned()))),
        (None, None) => None,
    };
    if let Some((start, nights)) = nights {
        let caption = match nights {
            Some(nights) => format!("{nights} {}", tr(BEDTIME_CAPTION)),
            None => tr(BEDTIME_CAPTION).to_owned(),
        };
        rows.push(RuleRow {
            icon: "sterenn-tour-bedtime",
            title: fill(
                &fill(tr(BEDTIME), &parental_rules::clock(start)),
                &parental_rules::clock(rules.bedtime_end),
            ),
            caption,
            more_time: false,
        });
    }
    // The session closes at some point: the warnings before it, and the
    // way to ask for more time
    if rules.limit_enabled || bedtime {
        rows.push(RuleRow {
            icon: "sterenn-tour-warning",
            title: tr(WARNED).to_owned(),
            caption: tr(WARNED_CAPTION).to_owned(),
            more_time: false,
        });
        rows.push(RuleRow {
            icon: "sterenn-tour-more-time",
            title: tr(MORE_TIME).to_owned(),
            caption: tr(if sterenn_apps::parental_code::has_code() {
                MORE_TIME_CODE_CAPTION
            } else {
                MORE_TIME_CAPTION
            })
            .to_owned(),
            more_time: true,
        });
    }
    if rules.filters_web() {
        rows.push(RuleRow {
            icon: "sterenn-tour-web-filter",
            title: tr(WEB).to_owned(),
            caption: tr(if rules.only_allowed {
                WEB_ONLY_CAPTION
            } else {
                WEB_CAPTION
            })
            .to_owned(),
            more_time: false,
        });
    }
    rows
}

/// The child's tour: its look, its rules when it has some turned on, its
/// apps
pub(super) fn pages(child: &Child) -> Vec<Page> {
    // (No note under the pictures and the wallpapers: they need the room)
    let look = Page::new(
        WELCOME,
        Some("This computer is ready for you. Start by choosing your picture and your wallpaper."),
        Body::ChildLook,
    );
    let rules = Page {
        note: Some("Only the rules your parents turned on show here."),
        ..Page::new(
            "Your rules",
            Some("Your parents set up this computer for you. Here is what changes."),
            Body::ChildRules,
        )
    };
    let apps = Page {
        note: Some("To change your picture or your wallpaper later, open “First steps” again."),
        ..Page::new(
            "Apps for you",
            Some("Here is what you can use on this computer."),
            Body::ChildApps,
        )
    };
    if rule_rows(child).is_empty() {
        vec![look, apps]
    } else {
        vec![look, rules, apps]
    }
}

impl<T: Tour> App<T> {
    /// The child's first page: its picture and its wallpaper, bigger than
    /// on the adults' page (each choice applies at once)
    pub(super) fn child_look_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let faces: Vec<Element<'a, Message>> = self
            .avatars
            .iter()
            .enumerate()
            .map(|(i, (path, handle))| {
                style::picture_button(
                    handle.clone(),
                    CHILD_AVATAR,
                    self.avatar == Some(i),
                    format!("{}: {}", tr("Your own picture"), style::image_name(path)),
                    Message::Avatar(i),
                )
            })
            .collect();
        let thumbs: Vec<Element<'a, Message>> = self
            .wallpapers
            .iter()
            .enumerate()
            .map(|(i, (path, handle))| {
                let chosen = self.wallpaper.as_deref() == Some(path.as_path());
                // As on the adults' page: the keyboard's focus shows on the
                // chosen one too (style::card_style)
                let image = widget::image(handle.clone())
                    .content_fit(cosmic::iced::ContentFit::Cover)
                    .border_radius([9.0; 4])
                    .width(92)
                    .height(52);
                widget::button::custom_image_button(image, None)
                    .padding(0)
                    .class(style::card_style(chosen))
                    .name(format!(
                        "{}: {}",
                        tr("Your wallpaper"),
                        style::image_name(path)
                    ))
                    .selected(chosen)
                    .on_press(Message::Wallpaper(i))
                    .into()
            })
            .collect();
        // A last row that is not full stays in the middle (pictures to pick
        // are centered, docs/interface.md)
        let grid = |items| {
            widget::flex_row(items)
                .row_spacing(space_s)
                .column_spacing(space_s)
                .width(Length::Fill)
                .justify_content(widget::JustifyContent::CENTER)
        };
        let mut column = widget::column::with_capacity(4).spacing(space_s);
        if !faces.is_empty() {
            column = column.push(heading("Your own picture")).push(grid(faces));
        }
        if !thumbs.is_empty() {
            column = column.push(heading("Your wallpaper")).push(grid(thumbs));
        }
        column.into()
    }

    /// The child's rules: one row for each rule its parents turned on
    pub(super) fn child_rules_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let Some(child) = &self.child else {
            return widget::space::horizontal().into();
        };
        let rows = rule_rows(child)
            .into_iter()
            .map(|rule| {
                let mut items: Vec<Element<'a, Message>> = vec![
                    widget::icon::from_name(rule.icon).size(40).into(),
                    widget::column::with_capacity(2)
                        .spacing(2)
                        .push(text::heading(rule.title))
                        .push(dim_caption(rule.caption).wrapping(Wrapping::Word))
                        .width(Length::Fill)
                        .into(),
                ];
                if rule.more_time {
                    items.push(action_button(
                        SEE_HOW,
                        MORE_TIME,
                        &Action::Launch(&[PARENTAL, "--more-time"]),
                    ));
                }
                settings::item_row(items).spacing(space_s).into()
            })
            .collect();
        section(rows)
    }

    /// The child's apps: a tile each, with what it is for and the button
    /// that opens it, then whom to ask for another one and where they all
    /// are
    pub(super) fn child_apps_view<'a>(&'a self, space_s: u16) -> Element<'a, Message> {
        let Some(child) = &self.child else {
            return widget::space::horizontal().into();
        };
        let tiles = child
            .apps
            .iter()
            .enumerate()
            .map(|(i, app)| {
                widget::row::with_capacity(3)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(widget::icon::from_name(app.icon.as_str()).size(32))
                    .push(
                        // (A long name is cut, the caption may take two
                        // lines)
                        widget::column::with_capacity(2)
                            .spacing(2)
                            .push(text::heading(app.name.as_str()).wrapping(Wrapping::None))
                            .push(dim_caption(tr(app.caption)).wrapping(Wrapping::Word))
                            .apply(widget::container)
                            .width(Length::Fill)
                            .clip(true),
                    )
                    .push(
                        widget::button::standard(tr("Open"))
                            .on_press_maybe((!self.leaving).then_some(Message::OpenApp(i))),
                    )
                    .apply(widget::container)
                    .padding([theme::spacing().space_xs, space_s])
                    .center_y(Length::Fixed(APP_TILE_HEIGHT))
                    .width(Length::Fill)
                    .class(theme::Container::List)
                    .into()
            })
            .collect();
        let missing = tr(if child.rules.apps_enabled {
            MISSING_ALLOW
        } else {
            MISSING_INSTALL
        });
        widget::column::with_capacity(4)
            .spacing(theme::spacing().space_xs)
            .align_x(Alignment::Center)
            .push(apps::grid(tiles))
            .push(widget::space::vertical().height(theme::spacing().space_xxs))
            .push(
                dim_caption(missing)
                    .align_x(Alignment::Center)
                    .wrapping(Wrapping::Word),
            )
            .push(library_line(child.bottom_bar))
            .into()
    }

    /// Opens an app of the child's last page (its launcher, as the app
    /// library would)
    pub(super) fn open_child_app(&mut self, i: usize) -> Task<Message> {
        let Some(app) = self.child.as_ref().and_then(|child| child.apps.get(i)) else {
            return Task::none();
        };
        let Some(path) = launcher(&app.id) else {
            return Task::none();
        };
        failure::launch(
            "gio",
            &["launch", &path.to_string_lossy()],
            app.name.clone(),
            Message::OpenApp(i),
            Message::Failed,
        )
    }
}

/// Where every app is: the sentence, with the app library's button drawn in
/// it as the panel shows it (white on a disc of the accent color), dimmed as
/// the other notes of the page
fn library_line<'a>(bottom_bar: bool) -> Element<'a, Message> {
    let line = tr(if bottom_bar {
        LIBRARY_BOTTOM
    } else {
        LIBRARY_TOP
    });
    let (before, after) = line.split_once("{}").unwrap_or((line, ""));
    // (as high as the keys drawn in the notes)
    let button = widget::icon::from_name("view-app-grid-symbolic")
        .size(14)
        .apply(widget::container)
        .padding(3)
        .class(theme::Container::custom(|theme| {
            let cosmic = theme.cosmic();
            cosmic::iced::widget::container::Style {
                icon_color: Some(cosmic.accent.on.into()),
                background: Some(cosmic::iced::Color::from(cosmic.accent_color()).into()),
                border: cosmic::iced::Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        }));
    let after = after.trim_start();
    // A period right after the button stands against it, as after a word
    let glued = after.starts_with(['.', ',', ':', ';', '!', '?']);
    let button: Element<'a, Message> = if glued {
        widget::row::with_capacity(2)
            .spacing(1)
            .align_y(Alignment::Center)
            .push(button)
            .push(dim_caption(after))
            .into()
    } else {
        button.into()
    };
    widget::row::with_capacity(3)
        .spacing(theme::spacing().space_xxs)
        .align_y(Alignment::Center)
        .push(dim_caption(before.trim_end()))
        .push(button)
        .push_maybe((!glued).then(|| dim_caption(after)))
        .into()
}

/// An app tile's height: its name and two lines of caption, in every
/// language (as the live tour's highlight cards)
const APP_TILE_HEIGHT: f32 = 80.0;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn child(rules: Rules) -> Child {
        Child {
            name: "Léa".into(),
            rules,
            left_today: Some(2 * 3600),
            apps: Vec::new(),
            school_apps: Vec::new(),
            bottom_bar: false,
        }
    }

    fn app(id: &str) -> parental_apps::App {
        parental_apps::App {
            id: id.into(),
            name: id.rsplit('.').next().unwrap_or(id).into(),
            comment: String::new(),
            icon: id.into(),
            flatpak: Some(id.into()),
            program: None,
            categories: Vec::new(),
        }
    }

    #[test]
    fn says_the_rules_turned_on_only() {
        // Everything on: the limit and where the time left shows, the
        // bedtime, the warnings, more time, the protected internet
        let all = rule_rows(&child(Rules::default()));
        let icons: Vec<&str> = all.iter().map(|row| row.icon).collect();
        assert_eq!(
            icons,
            [
                "sterenn-tour-time",
                "sterenn-tour-disc",
                "sterenn-tour-bedtime",
                "sterenn-tour-warning",
                "sterenn-tour-more-time",
                "sterenn-tour-web-filter",
            ]
        );
        assert_eq!(all[0].title, "2 h a day, 3 h at the weekend");
        assert!(all[0].caption.ends_with("Today, you have 2 h left."));
        assert_eq!(all[1].title, "The disc at the top of the screen");
        assert_eq!(all[2].title, "No computer from 20:30 to 07:00");
        assert!(
            all[2]
                .caption
                .starts_with("On Friday and Saturday evenings, from 21:30. ")
        );
        assert!(all.iter().filter(|row| row.more_time).count() == 1);
        // The same time every day is said once, as the same hours every
        // night
        let same = Rules {
            limits: [120; 7],
            bedtime_start_weekend: 20 * 60 + 30,
            ..Rules::default()
        };
        let rows = rule_rows(&child(same));
        assert_eq!(rows[0].title, "2 h a day");
        assert_eq!(rows[2].caption, BEDTIME_CAPTION);
        // A day of its own: from the least to the most
        let mut wednesday = Rules::default();
        wednesday.limits[2] = 4 * 60;
        assert_eq!(
            rule_rows(&child(wednesday))[0].title,
            "Between 2 h and 4 h a day"
        );
        // Bedtime only on Friday and Saturday evenings
        let weekend = Rules {
            bedtime_start: 7 * 60,
            bedtime_start_weekend: 23 * 60,
            ..Rules::default()
        };
        let rows = rule_rows(&child(weekend));
        assert_eq!(rows[2].title, "No computer from 23:00 to 07:00");
        assert!(rows[2].caption.starts_with(BEDTIME_WEEKEND_ONLY));
        // With one bar at the bottom, the disc is there
        let mut bar = child(Rules::default());
        bar.bottom_bar = true;
        assert_eq!(rule_rows(&bar)[1].title, DISC_BOTTOM);
        // Bedtime only: a crescent in the panel, no disc to tell about
        let night = Rules {
            limit_enabled: false,
            ..Rules::default()
        };
        assert_eq!(rule_rows(&child(night))[0].icon, "sterenn-tour-bedtime");
        // Only the web filter: no warnings, nothing to ask more time for
        let web = Rules {
            limit_enabled: false,
            bedtime_enabled: false,
            ..Rules::default()
        };
        let rows = rule_rows(&child(web));
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].icon, "sterenn-tour-web-filter");
        // A bedtime that starts when it ends is no bedtime
        let no_night = Rules {
            limit_enabled: false,
            web_filter: false,
            bedtime_start: 60,
            bedtime_start_weekend: 60,
            bedtime_end: 60,
            ..Rules::default()
        };
        assert!(rule_rows(&child(no_night)).is_empty());
    }

    #[test]
    fn no_time_left_is_not_said() {
        let mut lea = child(Rules::default());
        lea.left_today = Some(0);
        assert_eq!(rule_rows(&lea)[0].caption, LIMIT_CAPTION);
        lea.left_today = None;
        assert_eq!(rule_rows(&lea)[0].caption, LIMIT_CAPTION);
    }

    /// The apps for school a parent keeps once the time is used up: until
    /// bedtime, or the rest of the day without one
    #[test]
    fn says_the_apps_for_school() {
        let mut lea = child(Rules::default());
        lea.left_today = None;
        lea.school_apps = vec!["LibreOffice".into(), "GCompris".into(), "Scratch".into()];
        assert_eq!(
            rule_rows(&lea)[0].caption,
            format!(
                "{LIMIT_CAPTION} Then, for school, you can still use LibreOffice, GCompris and Scratch until bedtime."
            )
        );
        lea.rules.bedtime_enabled = false;
        lea.school_apps.truncate(1);
        assert_eq!(
            rule_rows(&lea)[0].caption,
            format!("{LIMIT_CAPTION} Then, for school, you can still use LibreOffice.")
        );
    }

    #[test]
    fn says_the_session_stays_open_with_only_a_warning() {
        let mut lea = child(Rules {
            warn_only: true,
            ..Rules::default()
        });
        lea.left_today = None;
        assert_eq!(
            rule_rows(&lea)[0].caption,
            format!("{LIMIT_CAPTION} {WARN_UNTIL_BEDTIME}")
        );
    }

    #[test]
    fn tour_has_a_rules_page_when_a_rule_is_on() {
        let bodies = |rules: Rules| -> Vec<&'static str> {
            pages(&child(rules)).iter().map(|page| page.title).collect()
        };
        assert_eq!(
            bodies(Rules::default()),
            [WELCOME, "Your rules", "Apps for you"]
        );
        assert_eq!(bodies(Rules::none()), [WELCOME, "Apps for you"]);
    }

    #[test]
    fn shows_the_apps_installed_and_allowed() {
        let installed: Vec<parental_apps::App> = [
            "org.gnome.Calculator",
            "edu.mit.Scratch",
            "org.mozilla.firefox",
            "org.example.Unknown",
        ]
        .into_iter()
        .map(app)
        .collect();
        let ids = |rules: &Rules| -> Vec<String> {
            apps_shown(&installed, rules)
                .into_iter()
                .map(|app| app.id)
                .collect()
        };
        // In the list's order, whatever the order they are installed in,
        // and nothing the list does not have
        assert_eq!(
            ids(&Rules::default()),
            [
                "org.mozilla.firefox",
                "edu.mit.Scratch",
                "org.gnome.Calculator"
            ]
        );
        // A parent chose the applications: only those
        let allowed: BTreeSet<String> = ["edu.mit.Scratch".to_owned()].into();
        assert_eq!(ids(&Rules::new_child(allowed)), ["edu.mit.Scratch"]);
        // Never more than the page holds
        let every: Vec<parental_apps::App> = APPS.iter().map(|(id, _)| app(id)).collect();
        assert_eq!(apps_shown(&every, &Rules::default()).len(), APPS_SHOWN);
    }

    #[test]
    fn durations() {
        assert_eq!(duration(2 * 3600), "2 h");
        assert_eq!(duration(80 * 60), "1 h 20 min");
        assert_eq!(duration(65 * 60), "1 h 05 min");
        assert_eq!(duration(25 * 60), "25 min");
        // A started minute counts
        assert_eq!(duration(61), "2 min");
    }

    /// The pictures and the wallpapers end at the same place: 9 pictures
    /// are as wide as 6 wallpapers, to a pixel (gaps of 16)
    #[test]
    fn pictures_line_up_with_wallpapers() {
        let pictures = 9 * i32::from(CHILD_AVATAR) + 8 * 16;
        let wallpapers = 6 * 92 + 5 * 16;
        assert!(
            (pictures - wallpapers).abs() <= 1,
            "{pictures} {wallpapers}"
        );
    }
}
