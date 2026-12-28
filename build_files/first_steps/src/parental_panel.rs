// Parental controls, in a child's panel: today's time left as a disc that
// empties, like a kitchen timer, and on a click, how long is left, when the
// session closes, bedtime and "Ask for more time".
//
// The disc is full when no limit applies today, a crescent when bedtime
// closes the session before the screen time runs out, and in the warning
// color, with the minutes beside it, for the last 10 minutes.
//
// COSMIC's panel starts the applet in every session (PANEL_ID in the
// panel's settings: 20-cosmic.sh, layout.rs). It shows only for an account
// whose rules limit the time or set a bedtime.

use super::*;
use cosmic::applet::token::subscription::{
    TokenRequest, TokenUpdate, activation_token_subscription,
};
use cosmic::cctk::sctk::reexports::calloop;
use cosmic::iced::{Subscription, window};

/// The applet's id: its launcher's name, as the panel's settings list it
pub(super) const PANEL_ID: &str = "io.github.sterenn_os.ParentalControls.Panel";
/// The time left is read again this often (the service counts it every 15 s)
const REFRESH: std::time::Duration = std::time::Duration::from_secs(10);
/// The last minutes, in the warning color
const LOW: u64 = 600;

/// Every text of the applet, for the translation check
pub(super) const TEXTS: &[&str] = &[
    "{} left",
    "Your time is up",
    "No time limit today",
    "A parent removed today’s limit.",
    "out of {} today",
    "Your session closes at {}",
    "No computer from {}",
    "Only the apps for school stay open",
    "At {}, only the apps for school stay open",
    "Time over by {}",
    "Your session stays open",
    "Your screen time ends at {}",
];

/// `--panel`: the applet for a child. An account without rules waits
/// without a surface, and looks for rules now and then: a parent can make
/// it a child's account while its session is open
pub(super) fn run() -> cosmic::iced::Result {
    const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(60);
    let user = session_user();
    while Rules::load(&user).is_none() {
        std::thread::sleep(LOOK_AGAIN);
    }
    cosmic::applet::run::<Panel>(user)
}

/// What the rules leave today, as the applet shows it
#[derive(Clone, Debug, PartialEq)]
pub(super) struct TimeLeft {
    /// Seconds before the session closes (None: no end today)
    remaining: Option<u64>,
    /// Today's screen time, more time included, and the time used, in
    /// seconds (allowed None: no limit today)
    allowed: Option<u64>,
    used: u64,
    /// Bedtime closes the session, before the screen time runs out
    bedtime_ends: bool,
    /// When the session closes and when bedtime starts, in minutes after
    /// midnight
    end: Option<u32>,
    bedtime: Option<u32>,
    /// A parent gave "No limit today"
    lifted: bool,
    /// The time is up, only the apps for school stay open (until `end`),
    /// or that comes at `end`
    school: bool,
    school_next: bool,
    /// The time is up, the session stays open with only a warning (until
    /// `end`), or the screen time ends at `end`, with only a warning
    over: bool,
    warn_next: bool,
}

impl TimeLeft {
    /// None: the rules limit neither the screen time nor the hours
    pub(super) fn new(
        rules: &Rules,
        used: u64,
        extra: &[parental_rules::Grant],
        now: &Now,
    ) -> Option<TimeLeft> {
        if !rules.limit_enabled && !rules.has_bedtime() {
            return None;
        }
        let verdict = parental_rules::verdict(rules, used, extra, now);
        let left_today = verdict
            .allowed_today
            .map(|allowed| allowed.saturating_sub(used));
        // More than a day: "No limit today" also lifted tonight's bedtime,
        // the session has no end before tomorrow's
        let remaining = verdict
            .remaining
            .filter(|remaining| *remaining <= 24 * 3600);
        Some(TimeLeft {
            remaining,
            allowed: verdict.allowed_today,
            used,
            bedtime_ends: remaining
                .is_some_and(|remaining| left_today.is_none_or(|left| remaining < left)),
            end: remaining
                .filter(|remaining| *remaining > 0)
                .map(|remaining| now.minute_in(remaining)),
            bedtime: rules.bedtime_tonight(now.weekday),
            lifted: extra
                .iter()
                .any(|grant| grant.today(now) && grant.minutes == 0),
            school: verdict.school,
            school_next: verdict.school_next,
            over: verdict.over,
            warn_next: verdict.warn_next,
        })
    }

    fn read(user: &str) -> Option<TimeLeft> {
        let rules = Rules::load(user)?;
        let now = Now::read()?;
        let used = parental_rules::used_now(user, &now);
        TimeLeft::new(&rules, used, &parental_rules::load_extra(user), &now)
    }

    /// The panel's icon
    pub(super) fn look(&self) -> Look {
        let low = self.remaining.is_some_and(|remaining| remaining <= LOW);
        // The time is up: an empty disc, whatever the time to bedtime
        if self.school || self.over {
            return Look::Disc {
                left: 0.0,
                low: true,
            };
        }
        match (self.remaining, self.allowed) {
            (None, _) => Look::Full,
            (Some(_), _) if self.bedtime_ends => Look::Moon { low },
            (Some(remaining), Some(allowed)) => Look::Disc {
                left: if allowed == 0 {
                    0.0
                } else {
                    (remaining as f32 / allowed as f32).clamp(0.0, 1.0)
                },
                low,
            },
            (Some(_), None) => Look::Full,
        }
    }

    /// The popup's title
    fn title(&self) -> String {
        if self.school {
            return tr("Your time is up").to_owned();
        }
        if self.over {
            let over = self
                .allowed
                .map_or(0, |allowed| self.used.saturating_sub(allowed));
            return fill(tr("Time over by {}"), &duration(over));
        }
        match self.remaining {
            None => tr("No time limit today").to_owned(),
            Some(0) => tr("Your time is up").to_owned(),
            Some(remaining) => fill(tr("{} left"), &duration_left(remaining)),
        }
    }

    /// Under the title: today's screen time (the bar above shows the part
    /// left), or why there is no limit
    fn caption(&self) -> Option<String> {
        if let Some(allowed) = self.allowed {
            Some(fill(tr("out of {} today"), &duration(allowed)))
        } else {
            self.lifted
                .then(|| tr("A parent removed today’s limit.").to_owned())
        }
    }

    /// The part of the bar still to use (None: no bar, no limit today).
    /// Past the limit with only a warning, a full bar in the warning color
    fn bar(&self) -> Option<f32> {
        if self.over {
            return Some(1.0);
        }
        let allowed = self.allowed.filter(|allowed| *allowed > 0)?;
        Some(allowed.saturating_sub(self.used) as f32 / allowed as f32)
    }

    /// The lines under the bar: when the session closes, and bedtime when
    /// it is not that same time (none once a parent lifted it for tonight)
    fn lines(&self) -> Vec<(Glyph, String)> {
        let mut lines = Vec::new();
        if self.school {
            lines.push((
                Glyph::Clock,
                tr("Only the apps for school stay open").to_owned(),
            ));
        }
        // Past the limit: the session stays open, then bedtime closes it
        if self.over {
            lines.push((Glyph::Clock, tr("Your session stays open").to_owned()));
        }
        if let Some(end) = self.end.filter(|_| !self.over) {
            let at = parental_rules::clock(end);
            lines.push(if self.school_next {
                (
                    Glyph::Clock,
                    fill(tr("At {}, only the apps for school stay open"), &at),
                )
            } else if self.warn_next {
                (Glyph::Clock, fill(tr("Your screen time ends at {}"), &at))
            } else {
                (
                    if self.school {
                        Glyph::Moon
                    } else {
                        Glyph::Clock
                    },
                    fill(tr("Your session closes at {}"), &at),
                )
            });
        }
        if let Some(start) = self
            .bedtime
            .filter(|start| self.remaining.is_some() && (self.over || self.end != Some(*start)))
        {
            lines.push((
                Glyph::Moon,
                fill(tr("No computer from {}"), &parental_rules::clock(start)),
            ));
        }
        lines
    }

    /// The last minutes, said beside the icon: "8 min" (None before them,
    /// and once the time is up)
    fn last_minutes(&self) -> Option<String> {
        self.remaining
            .filter(|remaining| !self.school && !self.over && (1..=LOW).contains(remaining))
            .map(duration_left)
    }

    /// "Ask for more time": while the session has an end today
    fn can_ask(&self) -> bool {
        self.remaining.is_some() || self.school || self.over
    }
}

/// "1 h 20", rounded up: one minute shows until the very end
fn duration_left(seconds: u64) -> String {
    duration(seconds.div_ceil(60) * 60)
}

/// The panel's icon
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Look {
    /// The part of today's screen time left
    Disc { left: f32, low: bool },
    /// Bedtime closes the session
    Moon { low: bool },
    /// No limit today
    Full,
}

/// The small drawings of the popup's lines
#[derive(Clone, Copy, Debug, PartialEq)]
enum Glyph {
    Clock,
    Moon,
}

/// "#rrggbb" of a theme color
fn hex(color: cosmic::cosmic_theme::palette::Srgba) -> String {
    let color: cosmic::cosmic_theme::palette::Srgba<u8> = color.into_format();
    format!("#{:02x}{:02x}{:02x}", color.red, color.green, color.blue)
}

/// The crescent, in a 24 px box
const MOON: &str = "M15.5 4.2a8 8 0 1 0 4.3 12.1 6.6 6.6 0 0 1-4.3-12.1z";

/// The panel's icon as an SVG: a faint ring (a plain one for the last
/// minutes, when the slice is thin) and, from the top, clockwise, a slice
/// for what is left
fn icon_svg(look: Look, color: &str, warning: &str) -> String {
    let svg = |body: String| {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
    };
    match look {
        Look::Moon { low } => svg(format!(
            r#"<path d="{MOON}" fill="{}"/>"#,
            if low { warning } else { color }
        )),
        Look::Full | Look::Disc { .. } => {
            let (left, color, ring) = match look {
                Look::Disc { left, low: true } => (left, warning, "1"),
                Look::Disc { left, low: false } => (left, color, ".5"),
                _ => (1.0, color, ".5"),
            };
            let ring = format!(
                r#"<circle cx="12" cy="12" r="9.2" fill="none" stroke="{color}" stroke-opacity="{ring}" stroke-width="1.6"/>"#
            );
            let r = 6.4_f32;
            let slice = if left >= 0.999 {
                format!(r#"<circle cx="12" cy="12" r="{r}" fill="{color}"/>"#)
            } else if left <= 0.001 {
                String::new()
            } else {
                let angle = std::f32::consts::TAU * left;
                let (x, y) = (12.0 + r * angle.sin(), 12.0 - r * angle.cos());
                let large = u8::from(left > 0.5);
                format!(
                    r#"<path d="M12 12V{:.2}A{r} {r} 0 {large} 1 {x:.2} {y:.2}Z" fill="{color}"/>"#,
                    12.0 - r
                )
            };
            svg(ring + &slice)
        }
    }
}

/// A popup line's drawing (recolored by the theme: symbolic)
fn glyph_svg(glyph: Glyph) -> String {
    let body = match glyph {
        Glyph::Clock => {
            r##"<circle cx="12" cy="12" r="8.5" fill="none" stroke="#000" stroke-width="1.8"/><path d="M12 7.5V12l3 2" fill="none" stroke="#000" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>"##.to_owned()
        }
        Glyph::Moon => format!(
            r##"<path d="{MOON}" fill="none" stroke="#000" stroke-width="1.8" stroke-linejoin="round"/>"##
        ),
    };
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{body}</svg>"#)
}

#[derive(Clone, Debug)]
pub(super) enum PanelMessage {
    TogglePopup,
    PopupClosed(window::Id),
    Tick,
    AskMoreTime,
    Token(TokenUpdate),
    /// The tooltip's surface, which libcosmic opens and closes
    Surface(cosmic::surface::Action<PanelMessage>),
}

struct Panel {
    core: Core,
    user: String,
    time: Option<TimeLeft>,
    popup: Option<window::Id>,
    /// Where to ask for an activation token, so that the "more time"
    /// window opens in front
    token: Option<calloop::channel::Sender<TokenRequest>>,
}

impl cosmic::Application for Panel {
    type Executor = cosmic::executor::Default;
    type Flags = String;
    type Message = PanelMessage;
    const APP_ID: &'static str = PANEL_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, user: String) -> (Self, Task<PanelMessage>) {
        let time = TimeLeft::read(&user);
        let panel = Panel {
            core,
            user,
            time,
            popup: None,
            token: None,
        };
        (panel, Task::none())
    }

    fn on_close_requested(&self, id: window::Id) -> Option<PanelMessage> {
        Some(PanelMessage::PopupClosed(id))
    }

    fn subscription(&self) -> Subscription<PanelMessage> {
        Subscription::batch([
            cosmic::iced::time::every(REFRESH).map(|_| PanelMessage::Tick),
            activation_token_subscription(0).map(PanelMessage::Token),
        ])
    }

    fn update(&mut self, message: PanelMessage) -> Task<PanelMessage> {
        match message {
            PanelMessage::Tick => {
                let time = TimeLeft::read(&self.user);
                // No time rule any more: the popup goes with the icon
                if time.is_none()
                    && let Some(popup) = self.popup.take()
                {
                    self.time = None;
                    return destroy(popup);
                }
                self.time = time;
            }
            PanelMessage::TogglePopup => {
                if let Some(popup) = self.popup.take() {
                    return destroy(popup);
                }
                self.time = TimeLeft::read(&self.user);
                return cosmic::surface::surface_task(cosmic::surface::action::app_popup(
                    |_| Default::default(),
                    |panel: &mut Panel| {
                        let id = window::Id::unique();
                        panel.popup = Some(id);
                        panel.core.applet.get_popup_settings(
                            panel.core.main_window_id().unwrap_or(window::Id::RESERVED),
                            id,
                            Some((1, 1)),
                            None,
                            None,
                        )
                    },
                    None,
                ));
            }
            PanelMessage::PopupClosed(id) => {
                if self.popup == Some(id) {
                    self.popup = None;
                }
            }
            PanelMessage::AskMoreTime => {
                let exec = format!("{} --more-time", self_path());
                match &self.token {
                    Some(token) => {
                        let _ = token.send(TokenRequest {
                            app_id: PANEL_ID.to_owned(),
                            exec,
                        });
                    }
                    None => more_time_window(None),
                }
                if let Some(popup) = self.popup.take() {
                    return destroy(popup);
                }
            }
            PanelMessage::Token(update) => match update {
                TokenUpdate::Init(sender) => self.token = Some(sender),
                TokenUpdate::Finished => self.token = None,
                TokenUpdate::ActivationToken { token, .. } => more_time_window(token),
            },
            PanelMessage::Surface(action) => return cosmic::surface::surface_task(action),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, PanelMessage> {
        let Some(time) = &self.time else {
            // Nothing to show: no width in the panel
            return self.core.applet.autosize_window(nothing()).into();
        };
        let applet = &self.core.applet;
        let (size, _) = applet.suggested_size(true);
        let icon = panel_icon(time.look(), size);
        // The last minutes are written beside the disc, in its color (a
        // panel on a side of the screen has no room for them)
        let button = match time.last_minutes().filter(|_| applet.is_horizontal()) {
            Some(minutes) => {
                let (major, minor) = applet.suggested_padding(true);
                let minutes = applet.text(minutes).class(theme::Text::Custom(|theme| {
                    cosmic::iced::widget::text::Style {
                        color: Some(theme.cosmic().warning_color().into()),
                        ..Default::default()
                    }
                }));
                widget::button::custom(
                    widget::row::with_capacity(2)
                        .spacing(theme::spacing().space_xxs)
                        .align_y(Alignment::Center)
                        .push(icon)
                        .push(minutes),
                )
                .padding([minor, major])
                .class(theme::Button::AppletIcon)
            }
            None => applet.button_from_element(icon, true),
        };
        // What the popup's title says, for a pointer over the icon and for
        // a screen reader
        let title = time.title();
        let button = button
            .name(title.clone())
            .on_press_down(PanelMessage::TogglePopup);
        let button = applet.applet_tooltip(
            button,
            title,
            self.popup.is_some(),
            PanelMessage::Surface,
            None,
        );
        applet.autosize_window(button).into()
    }

    fn view_window(&self, _id: window::Id) -> Element<'_, PanelMessage> {
        let Some(time) = &self.time else {
            return nothing();
        };
        let popup = self
            .core
            .applet
            .popup_container(popup(time, PanelMessage::AskMoreTime));
        sterenn_apps::space_key::like_enter(popup.into())
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

/// The panel's icon, in the theme's colors, `size` pixels wide
pub(super) fn panel_icon<'a, M: 'a>(look: Look, size: u16) -> Element<'a, M> {
    let theme = theme::active();
    let cosmic = theme.cosmic();
    let svg = icon_svg(
        look,
        &hex(cosmic.on_bg_color()),
        &hex(cosmic.warning_color()),
    );
    widget::icon(widget::icon::from_svg_bytes(svg.into_bytes()).symbolic(false))
        .width(Length::Fixed(f32::from(size)))
        .height(Length::Fixed(f32::from(size)))
        .into()
}

/// The popup: how long is left (a bar for the screen time), then when the
/// session closes and bedtime, then "Ask for more time"
pub(super) fn popup<'a, M: Clone + 'static>(time: &TimeLeft, ask: M) -> Element<'a, M> {
    let cosmic_theme::Spacing {
        space_xxs,
        space_xs,
        space_s,
        ..
    } = theme::active().cosmic().spacing;
    let mut head = widget::column::with_capacity(3)
        .spacing(space_xs)
        .push(text::title3(time.title()));
    if let Some(left) = time.bar() {
        let mut bar = widget::progress_bar::determinate_linear(left)
            .width(Length::Fill)
            .girth(6);
        if time.over {
            bar = bar.bar_color(style::over_color(&theme::active()));
        }
        head = head.push(bar);
    }
    if let Some(caption) = time.caption() {
        head = head.push(style::dim_caption(caption).wrapping(Wrapping::Word));
    }
    let divider = || {
        cosmic::applet::padded_control(widget::divider::horizontal::default())
            .padding([space_xxs, space_s])
    };
    let mut content = widget::column::with_capacity(6)
        .width(Length::Fill)
        .padding([space_s, 0])
        .push(cosmic::applet::padded_control(head));
    let lines = time.lines();
    if !lines.is_empty() {
        content = content.push(divider());
        for (glyph, line) in lines {
            let icon = widget::icon(
                widget::icon::from_svg_bytes(glyph_svg(glyph).into_bytes()).symbolic(true),
            )
            .size(16);
            content = content.push(cosmic::applet::padded_control(
                widget::row::with_capacity(2)
                    .spacing(space_s)
                    .align_y(Alignment::Center)
                    .push(icon)
                    .push(text::body(line).wrapping(Wrapping::Word)),
            ));
        }
    }
    if time.can_ask() {
        // The whole width of the popup, the text in the middle
        let ask = widget::button::custom(
            widget::container(text::body(tr("Ask for more time")))
                .center_x(Length::Fill)
                .center_y(Length::Fill),
        )
        .name(tr("Ask for more time"))
        .width(Length::Fill)
        .height(Length::Fixed(f32::from(theme::active().cosmic().space_l())))
        .class(theme::Button::Suggested)
        .on_press(ask);
        content = content
            .push(divider())
            .push(cosmic::applet::padded_control(ask));
    }
    content.into()
}

/// An empty element: no width in the panel
fn nothing<'a>() -> Element<'a, PanelMessage> {
    widget::row::with_capacity(0).into()
}

fn destroy(popup: window::Id) -> Task<PanelMessage> {
    cosmic::surface::surface_task(cosmic::surface::action::destroy_popup(popup))
}

/// This program's file (the apps' program), to open its "more time" window
fn self_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.to_str().map(str::to_owned))
        .unwrap_or_else(|| "/usr/libexec/sterenn-parental-controls".to_owned())
}

/// The "more time" window, in front with the panel's token. Without the
/// panel's own connection, which is the applet's
fn more_time_window(token: Option<String>) {
    let mut command = sterenn_apps::this_app(std::process::Command::new(self_path()));
    command
        .arg("--more-time")
        .env_remove("WAYLAND_SOCKET")
        .env_remove("X_PRIVILEGED_WAYLAND_SOCKET");
    if let Some(token) = token {
        command
            .env("XDG_ACTIVATION_TOKEN", &token)
            .env("DESKTOP_STARTUP_ID", &token);
    }
    match command.spawn() {
        // Waited for in a thread, so that it leaves no zombie
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(error) => eprintln!("{}: {error}", self_path()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now(minute: u32) -> Now {
        Now {
            date: "2026-12-01".into(),
            minute,
            weekday: 2,
            unix: 1_764_547_200 + i64::from(minute) * 60,
        }
    }

    fn rules(limit: Option<u32>, bedtime: Option<(u32, u32)>) -> Rules {
        let mut rules = Rules::none();
        if let Some(minutes) = limit {
            rules.limit_enabled = true;
            rules.limits = [minutes; 7];
        }
        if let Some((start, end)) = bedtime {
            rules.bedtime_enabled = true;
            rules.bedtime_start = start;
            rules.bedtime_start_weekend = start;
            rules.bedtime_end = end;
        }
        rules
    }

    #[test]
    fn nothing_shows_without_a_time_rule() {
        let mut only_web = rules(None, None);
        only_web.web_filter = true;
        assert_eq!(TimeLeft::new(&only_web, 600, &[], &now(600)), None);
    }

    #[test]
    fn the_disc_shows_the_part_left() {
        // 2 h a day, 40 min used, at 16:42: 1 h 20 left, until 18:02
        let time =
            TimeLeft::new(&rules(Some(120), None), 2400, &[], &now(16 * 60 + 42)).expect("a limit");
        assert_eq!(time.remaining, Some(4800));
        assert_eq!(time.end, Some(18 * 60 + 2));
        let Look::Disc { left, low } = time.look() else {
            panic!("a disc");
        };
        assert!((left - 2.0 / 3.0).abs() < 0.01);
        assert!(!low);
        assert_eq!(time.bar(), Some(left));
        assert!(time.can_ask());
        assert_eq!(time.lines().len(), 1);
    }

    #[test]
    fn the_apps_for_school_once_the_time_is_up() {
        // 1 h a day, bedtime at 21:00, the apps for school kept
        let mut rules = rules(Some(60), Some((21 * 60, 7 * 60)));
        rules.school_enabled = true;
        let before = TimeLeft::new(&rules, 1800, &[], &now(17 * 60)).expect("a limit");
        assert!(before.school_next && !before.school);
        assert_eq!(
            before.lines()[0].1,
            "At 17:30, only the apps for school stay open"
        );
        let after = TimeLeft::new(&rules, 3600, &[], &now(18 * 60)).expect("a limit");
        assert!(after.school && after.can_ask());
        assert_eq!(after.title(), "Your time is up");
        assert!(matches!(
            after.look(),
            Look::Disc {
                left: 0.0,
                low: true
            }
        ));
        let lines: Vec<String> = after.lines().into_iter().map(|(_, line)| line).collect();
        assert_eq!(
            lines,
            [
                "Only the apps for school stay open",
                "Your session closes at 21:00"
            ]
        );
    }

    #[test]
    fn only_a_warning_once_the_time_is_up() {
        // 1 h a day, bedtime at 21:00, only a warning
        let mut rules = rules(Some(60), Some((21 * 60, 7 * 60)));
        rules.warn_only = true;
        let before = TimeLeft::new(&rules, 1800, &[], &now(17 * 60)).expect("a limit");
        let lines: Vec<String> = before.lines().into_iter().map(|(_, line)| line).collect();
        assert_eq!(
            lines,
            ["Your screen time ends at 17:30", "No computer from 21:00"]
        );
        let after = TimeLeft::new(&rules, 3600 + 25 * 60, &[], &now(18 * 60)).expect("a limit");
        assert!(after.over && after.can_ask());
        assert_eq!(after.title(), "Time over by 25 min");
        assert_eq!(after.bar(), Some(1.0));
        assert!(matches!(after.look(), Look::Disc { low: true, .. }));
        let lines: Vec<String> = after.lines().into_iter().map(|(_, line)| line).collect();
        assert_eq!(lines, ["Your session stays open", "No computer from 21:00"]);
        // The last minutes before bedtime are not said beside the disc
        let late = TimeLeft::new(&rules, 4 * 3600, &[], &now(20 * 60 + 55)).expect("a limit");
        assert_eq!(late.last_minutes(), None);
    }

    #[test]
    fn the_last_minutes_are_low() {
        let time = TimeLeft::new(&rules(Some(60), None), 3300, &[], &now(600)).expect("a limit");
        assert!(matches!(time.look(), Look::Disc { low: true, .. }));
        // Said beside the disc, as the popup's title says them
        assert_eq!(time.last_minutes().as_deref(), Some("5 min"));
        assert_eq!(time.title(), "5 min left");
        // Not before the last 10 minutes, nor once the time is up
        let before = TimeLeft::new(&rules(Some(60), None), 2400, &[], &now(600)).expect("a limit");
        assert_eq!(before.last_minutes(), None);
        let after = TimeLeft::new(&rules(Some(60), None), 3600, &[], &now(600)).expect("a limit");
        assert_eq!(after.last_minutes(), None);
    }

    #[test]
    fn bedtime_shows_a_crescent_when_it_comes_first() {
        // 2 h left, bedtime at 20:30, now 19:30: bedtime closes the session
        let time = TimeLeft::new(
            &rules(Some(180), Some((20 * 60 + 30, 7 * 60))),
            3600,
            &[],
            &now(19 * 60 + 30),
        )
        .expect("rules");
        assert!(time.bedtime_ends);
        assert_eq!(time.look(), Look::Moon { low: false });
        // The session closes at bedtime: said once
        assert_eq!(time.lines().len(), 1);
        // Earlier in the day, the screen time runs out first: both lines
        let time = TimeLeft::new(
            &rules(Some(180), Some((20 * 60 + 30, 7 * 60))),
            3600,
            &[],
            &now(10 * 60),
        )
        .expect("rules");
        assert!(matches!(time.look(), Look::Disc { .. }));
        assert_eq!(time.lines().len(), 2);
    }

    #[test]
    fn a_lifted_limit_shows_a_full_disc() {
        let day = now(15 * 60);
        let lifted = [parental_rules::Grant::new(day.unix - 60, 0, true)];
        let time = TimeLeft::new(&rules(Some(120), None), 9000, &lifted, &day).expect("rules");
        assert_eq!(time.look(), Look::Full);
        assert!(time.lifted);
        assert!(time.caption().is_some());
        assert!(!time.can_ask());
        assert!(time.lines().is_empty());
    }

    /// "No limit" dated three days ahead (a clock that was wrong) is not
    /// said before its day
    #[test]
    fn a_limit_lifted_another_day_is_not_said() {
        let day = now(15 * 60);
        let given = parental_rules::Grant::new(day.unix, 0, true);
        let ahead = parental_rules::Grant::new(day.unix + 3 * 86_400, 0, true);
        // (2026-12-04 in days since 1970)
        let later = ahead.on(Some(20_791));
        for (grant, said) in [(given, true), (ahead, false), (later, false)] {
            let bedtime = rules(None, Some((20 * 60 + 30, 7 * 60)));
            let time = TimeLeft::new(&bedtime, 0, &[grant], &day).expect("rules");
            assert_eq!(time.lifted, said, "{grant:?}");
        }
    }

    #[test]
    fn no_limit_today_also_lifts_tonight() {
        // "No limit today" at 15:00, bedtime 20:30 to 7:00: no end tonight
        let day = now(15 * 60);
        let lifted = [parental_rules::Grant::new(day.unix - 60, 0, true)];
        let time = TimeLeft::new(
            &rules(Some(120), Some((20 * 60 + 30, 7 * 60))),
            9000,
            &lifted,
            &day,
        )
        .expect("rules");
        assert_eq!(time.remaining, None);
        assert_eq!(time.look(), Look::Full);
        assert!(time.lines().is_empty());
        // Given during bedtime in the morning: tonight's bedtime applies
        let morning = now(6 * 60);
        let lifted = [parental_rules::Grant::new(morning.unix - 60, 0, true)];
        let time = TimeLeft::new(
            &rules(None, Some((20 * 60 + 30, 7 * 60))),
            0,
            &lifted,
            &morning,
        )
        .expect("rules");
        assert_eq!(time.end, Some(20 * 60 + 30));
        assert!(time.lifted);
    }

    #[test]
    fn icons_are_drawn() {
        for look in [
            Look::Disc {
                left: 0.67,
                low: false,
            },
            Look::Disc {
                left: 0.2,
                low: true,
            },
            Look::Disc {
                left: 0.0,
                low: true,
            },
            Look::Moon { low: false },
            Look::Full,
        ] {
            let svg = icon_svg(look, "#ffffff", "#ffa37d");
            assert!(svg.starts_with("<svg") && svg.ends_with("</svg>"), "{svg}");
        }
        assert!(icon_svg(Look::Moon { low: true }, "#ffffff", "#ffa37d").contains("#ffa37d"));
        assert!(glyph_svg(Glyph::Clock).contains("circle"));
    }

    #[test]
    fn durations_left_round_up() {
        assert_eq!(duration_left(30), "1 min");
        assert_eq!(duration_left(4800), "1 h 20 min");
    }
}

#[cfg(test)]
#[path = "parental_panel_use_tests.rs"]
mod use_tests;
