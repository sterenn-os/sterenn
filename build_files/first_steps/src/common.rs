// What the tools of Control Center share (tools.rs): their toasts, their
// round symbol, the rows' text and symbols, and running a command in the
// background.

use cosmic::iced::Length;
use cosmic::iced::core::text::Wrapping;
use cosmic::widget;
use cosmic::{Apply, Element, theme};

/// A short message a page asks the window to show at the bottom (tools.rs
/// keeps one toaster for every page, so that pages made of several parts
/// show their messages the same way): its text, and maybe a button, with
/// its label and the page's message it sends
#[derive(Clone, Debug)]
pub struct ToastAsk<M> {
    pub text: String,
    pub action: Option<(String, Box<M>)>,
    /// The setting it is about, if any (SettingToasts)
    pub about: Option<&'static str>,
}

/// Asks the window for a toast. `wrap` is the page's message that carries it
pub fn toast<M: Send + 'static>(
    text: String,
    action: Option<(String, M)>,
    wrap: fn(ToastAsk<M>) -> M,
) -> cosmic::app::Task<M> {
    toast_about(None, text, action, wrap)
}

/// The same about a setting just changed (SettingToasts)
pub fn toast_about<M: Send + 'static>(
    about: Option<&'static str>,
    text: String,
    action: Option<(String, M)>,
    wrap: fn(ToastAsk<M>) -> M,
) -> cosmic::app::Task<M> {
    let action = action.map(|(label, message)| (label, Box::new(message)));
    cosmic::app::Task::done(cosmic::Action::App(wrap(ToastAsk {
        text,
        action,
        about,
    })))
}

/// The toast shown for each setting just changed, with its Undo: a newer
/// change of the same setting takes its place, since the earlier Undo
/// would only bring back what the page already shows
pub struct SettingToasts<Id>(Vec<(&'static str, Id)>);

impl<Id: Copy + PartialEq> SettingToasts<Id> {
    pub const fn new() -> Self {
        SettingToasts(Vec::new())
    }

    /// The toast about `about` is up: the earlier one about it, to close
    pub fn shown(&mut self, about: &'static str, id: Id) -> Option<Id> {
        let earlier = self
            .0
            .iter()
            .position(|(shown, _)| *shown == about)
            .map(|at| self.0.swap_remove(at).1);
        self.0.push((about, id));
        earlier
    }

    /// A toast went (its time was up, or it was closed or answered)
    pub fn closed(&mut self, id: Id) {
        self.0.retain(|(_, shown)| *shown != id);
    }
}

/// What a tool's row on the menu's pages says (tools.rs): nothing known
/// yet (its usual caption), not shown (nothing to do on this computer), how
/// things are, something that needs attention, or a change it is making
/// (with a spinner). Pending: nothing at all yet (an empty line), while
/// it is read for the first time on this computer (what the rows say is
/// kept, overview_kept.rs)
#[derive(Clone, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum Summary {
    Unknown,
    Hidden,
    Says(String),
    /// Something new for the person to take or leave: said on the first
    /// page as well, without the warning color
    Offers(String),
    Warns(String),
    Working(String),
    Pending,
}

/// What Escape, Alt + Left or the mouse's back button does on a tool's page
/// (tools_view.rs): something of the page first (a question taken back, a
/// field closed, a list of apps closed), nothing while a change runs in a
/// dialog, else up to the page it is under
#[derive(Clone, Debug)]
pub enum Back<M> {
    Page(M),
    Wait,
    Leave,
}

impl<M> Back<M> {
    /// The page's message wrapped in the window's
    pub fn map<N>(self, wrap: impl FnOnce(M) -> N) -> Back<N> {
        match self {
            Back::Page(message) => Back::Page(wrap(message)),
            Back::Wait => Back::Wait,
            Back::Leave => Back::Leave,
        }
    }
}

/// A tool's symbol on a disc of the accent color (style::icon_disc): on the
/// menu's pages and at the top of a tool
pub fn tool_icon<'a, M: 'static>(name: &'static str, size: u16) -> Element<'a, M> {
    crate::style::icon_disc(name, size)
}

pub use crate::i18n::fill;

/// The symbol in front of a row: in the accent color when it stands out
pub fn state_icon<'a, M: 'static>(name: &'static str, accent: bool) -> Element<'a, M> {
    let icon = symbol(name, 24).apply(widget::container);
    if accent {
        icon.class(theme::Container::custom(|theme| {
            cosmic::iced::widget::container::Style {
                icon_color: Some(theme.cosmic().accent_color().into()),
                ..Default::default()
            }
        }))
        .into()
    } else {
        icon.into()
    }
}

thread_local! {
    /// Whether a control with a padlock was drawn since the last look
    static PADLOCK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether a control with a padlock (`admin_only`) was drawn since the last
/// call
pub fn padlock_drawn() -> bool {
    PADLOCK.replace(false)
}

/// A control that asks for an administrator's password: a padlock in
/// front of it on an account that is not one (the tool's header says whose
/// password, tools_view.rs, or its warning's card, overview_status.rs). The
/// control alone for an administrator
pub fn admin_only<'a, M: 'static>(control: Element<'a, M>) -> Element<'a, M> {
    if crate::system::is_admin() {
        return control;
    }
    PADLOCK.set(true);
    widget::row::with_capacity(2)
        .spacing(theme::spacing().space_xxs)
        .align_y(cosmic::iced::Alignment::Center)
        .push(symbol("changes-prevent-symbolic", 16))
        .push(control)
        .into()
}

/// Where things stand, in front of a tool's first row: all well, something
/// to do, or nothing to judge (the row's own symbol)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Standing {
    Good,
    Warns,
    Plain(&'static str),
}

/// The symbol of a row that says where things stand: a green tick, the
/// warning sign in the warning color, or the row's own symbol
pub fn standing_icon<'a, M: 'static>(standing: Standing) -> Element<'a, M> {
    match standing {
        Standing::Good => crate::style::done_icon(24),
        Standing::Warns => symbol("dialog-warning-symbolic", 24)
            .apply(widget::container)
            .class(theme::Container::custom(|theme| {
                cosmic::iced::widget::container::Style {
                    icon_color: Some(theme.cosmic().warning_color().into()),
                    ..Default::default()
                }
            }))
            .into(),
        Standing::Plain(name) => state_icon(name, false),
    }
}

pub use crate::style::{
    dim_caption, row_title, switch_row, symbol, symbol_handle, with_field_error,
};

/// A row's text: a first line (usually its title, `row_title`), and a
/// dimmed caption under it, none when it is empty (the title says it all)
pub fn two_lines<'a, M: 'static>(first: Element<'a, M>, caption: String) -> Element<'a, M> {
    let lines = widget::column::with_capacity(2).spacing(2).push(first);
    let lines = if caption.is_empty() {
        lines
    } else {
        lines.push(dim_caption(caption).wrapping(Wrapping::Word))
    };
    lines.width(Length::Fill).into()
}

/// A row with its title and caption only (no first-line widget)
pub fn label<'a, M: 'static>(title: &'static str, caption: String) -> Element<'a, M> {
    two_lines(row_title(title).into(), caption)
}

/// What the image's screenshot test asks a page to show at once, from
/// STERENN_TOOLS_PREVIEW (tests/vm-lib.sh): "failure" (a failure card in
/// Free up space), "developer-tools" or "games" (that list open in Install
/// apps), "offline" (Web apps without fetching its sites' icons), "backup"
/// (a family backup set up), "phone" (a phone linked) or "rename" (Your
/// computer with a new name typed)
pub fn preview(what: &str) -> bool {
    std::env::var("STERENN_TOOLS_PREVIEW").is_ok_and(|value| value == what)
}

/// What a card calls a button that opens an app or a folder, when it did
/// not open: "Open Backups"
pub fn open_title(what: &str) -> String {
    fill(crate::i18n::tr("Open {}"), what)
}

pub use crate::process::spawn;

/// Reads something again in the background, for a page that already shows
/// what it knew (`known`): the page hears back only when it changed. Each
/// message draws the whole window again, which takes a moment in a virtual
/// machine without 3D acceleration, so nothing is sent for nothing.
pub fn read_if_changed<T, M>(
    known: T,
    read: impl FnOnce() -> T + Send + 'static,
    message: fn(T) -> M,
) -> cosmic::app::Task<M>
where
    T: PartialEq + Send + 'static,
    M: Send + 'static,
{
    cosmic::iced::Task::future(async move {
        let now = tokio::task::spawn_blocking(read).await.ok()?;
        (now != known).then(|| cosmic::Action::App(message(now)))
    })
    .and_then(cosmic::iced::Task::done)
}

/// Calls `read` again at each `every` in the background, and sends what it
/// gives only when that changed: a page that shows where something stands
/// redraws only then
pub fn changes<T>(every: std::time::Duration, read: fn() -> T) -> cosmic::iced::Subscription<T>
where
    T: Clone + PartialEq + Send + 'static,
{
    use cosmic::iced::futures::SinkExt;
    cosmic::iced::Subscription::run_with((every, read), |&(every, read)| {
        cosmic::iced::stream::channel(1, async move |mut output| {
            let mut last: Option<T> = None;
            loop {
                let Ok(now) = tokio::task::spawn_blocking(read).await else {
                    return;
                };
                if last.as_ref() != Some(&now) {
                    if output.send(now.clone()).await.is_err() {
                        return;
                    }
                    last = Some(now);
                }
                tokio::time::sleep(every).await;
            }
        })
    })
}

/// The words of work under way, for the translation check
pub const PROGRESS_TEXTS: &[&str] = &["{}%", "about {} min left", "about {} h left"];

/// The text of the row that says where things stand, at the top of a page
/// (Update, Protect your files, Get help from someone close): as high as a
/// title and two lines of caption in every state, so that nothing under it
/// moves when the state changes. An empty caption leaves the title alone.
pub fn status_text<'a, M: 'static>(title: String, caption: String) -> Element<'a, M> {
    let text = if caption.is_empty() {
        row_title(title).width(Length::Fill).into()
    } else {
        two_lines(row_title(title).into(), caption)
    };
    crate::style::at_least(text, status_room())
}

/// Work under way in that row: its title, the bar, and its figures under
/// it, the percentage first ("45% · 1.2 GB of 2.7 GB · about 3 min left")
pub fn progress_text<'a, M: Clone + 'static>(
    title: String,
    share: f32,
    figures: Vec<String>,
) -> Element<'a, M> {
    let lines = widget::column::with_capacity(3)
        .spacing(theme::spacing().space_xxxs)
        .push(row_title(title))
        .push(
            widget::progress_bar::determinate_linear(share.clamp(0.0, 1.0))
                .width(Length::Fill)
                .girth(6),
        )
        .push(dim_caption(figures.join(" · ")).wrapping(Wrapping::Word))
        .width(Length::Fill);
    crate::style::at_least(lines.into(), status_room())
}

/// A title and two lines of caption, never shown
fn status_room<'a, M: 'static>() -> Element<'a, M> {
    two_lines(row_title(" ").into(), " \n ".to_owned())
}

/// "45%", in the session language (rounded down: never 100% before the end)
pub fn percent(share: f32) -> String {
    let percent = (share.clamp(0.0, 1.0) * 100.0).floor() as u32;
    fill(crate::i18n::tr("{}%"), &percent.to_string())
}

/// "about 3 min left", "about 2 h left"
pub fn time_left(seconds: u64) -> String {
    let minutes = seconds.div_ceil(60).max(1);
    if minutes < 60 {
        fill(crate::i18n::tr("about {} min left"), &minutes.to_string())
    } else {
        fill(
            crate::i18n::tr("about {} h left"),
            &minutes.div_ceil(60).to_string(),
        )
    }
}

/// How fast a download goes, from the first figures seen: the time left
/// at that pace
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    since: std::time::Instant,
    from: u64,
}

impl Pace {
    /// The pace kept while the same download goes on (`done` grows), a new
    /// one when it starts again (None: no download)
    pub fn follow(pace: Option<Pace>, done: Option<u64>) -> Option<Pace> {
        let done = done?;
        match pace {
            Some(pace) if pace.from <= done => Some(pace),
            _ => Some(Pace {
                since: std::time::Instant::now(),
                from: done,
            }),
        }
    }

    /// Seconds left (None: too soon to say, or nothing came yet)
    pub fn left(&self, done: u64, total: u64) -> Option<u64> {
        seconds_left(
            self.since.elapsed(),
            done.saturating_sub(self.from),
            total.saturating_sub(done),
        )
    }
}

/// Seconds left at the pace of `came` bytes in `elapsed`, said once the
/// pace is known (ten seconds of figures)
fn seconds_left(elapsed: std::time::Duration, came: u64, left: u64) -> Option<u64> {
    if elapsed.as_secs() < 10 || came == 0 {
        return None;
    }
    Some((left as f64 * elapsed.as_secs_f64() / came as f64).ceil() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn says_the_time_left_once_known() {
        assert_eq!(seconds_left(Duration::from_secs(5), 100, 100), None);
        assert_eq!(seconds_left(Duration::from_secs(20), 0, 100), None);
        // 1 GB in 20 s, 3 GB left: a minute
        assert_eq!(
            seconds_left(Duration::from_secs(20), 1_000_000_000, 3_000_000_000),
            Some(60)
        );
        if sterenn_apps::host::in_english(crate::i18n::language()) {
            assert_eq!(time_left(1), "about 1 min left");
            assert_eq!(time_left(181), "about 4 min left");
            assert_eq!(time_left(3540), "about 59 min left");
            assert_eq!(time_left(3600), "about 1 h left");
            assert_eq!(percent(0.999), "99%");
        }
    }

    #[test]
    fn a_new_download_starts_a_new_pace() {
        let pace = Pace::follow(None, Some(500)).unwrap();
        assert_eq!(Pace::follow(Some(pace), Some(800)).unwrap().from, 500);
        assert_eq!(Pace::follow(Some(pace), Some(100)).unwrap().from, 100);
        assert!(Pace::follow(Some(pace), None).is_none());
    }

    #[test]
    fn a_setting_keeps_one_toast() {
        let mut toasts = SettingToasts::new();
        assert_eq!(toasts.shown("display", 1), None);
        assert_eq!(toasts.shown("theme", 2), None);
        // Display changed again: its first toast goes, the theme's stays
        assert_eq!(toasts.shown("display", 3), Some(1));
        assert_eq!(toasts.shown("theme", 4), Some(2));
        // Gone by itself: nothing left to close for it
        toasts.closed(3);
        assert_eq!(toasts.shown("display", 5), None);
    }
}
