#![allow(dead_code)] // each window's tests use the part they need
//! For the tests of each window: uses it as a person does, with the mouse and
//! the keyboard, and no screen. The window is the real one, with what it does
//! in the background, and it keeps its state from one step to the next
//! (fits_check.rs lays out a new one each time).

use cosmic::app::cosmic::Cosmic;
use cosmic::iced::advanced::clipboard;
use cosmic::iced::advanced::renderer::{Headless, Style};
use cosmic::iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput};
use cosmic::iced::advanced::widget::{Id, Operation};
use cosmic::iced::futures::StreamExt;
use cosmic::iced::futures::channel::mpsc;
use cosmic::iced::keyboard::{self, Key, Location, Modifiers, key::Named};
use cosmic::iced::mouse::{Cursor, Interaction};
use cosmic::iced::runtime::futures::{Executor, Runtime, subscription};
use cosmic::iced::runtime::user_interface::{Cache, State, UserInterface};
use cosmic::iced::runtime::{Action, clipboard as clip, task, window as windows};
use cosmic::iced::{Event, Pixels, Point, Rectangle, Size, Vector, mouse, window};
use std::any::Any;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sterenn_apps::host::{Host, Quit};

/// How long a person waits for something to show: the machine that builds
/// the image can be slow
const PATIENCE: Duration = Duration::from_secs(20);

/// Set in the process of a journey (`on_a_new_account`): its folder
const CHILD: &str = "STERENN_USE_FOLDER";

/// Runs `steps` in a process of its own, on an account just made and on a
/// system that has no program but those `steps` give it (`gives`). `test` is
/// the test's full name, as cargo prints it.
pub fn on_a_new_account(test: &str, steps: impl FnOnce(&Host)) {
    if let Some(folder) = std::env::var_os(CHILD) {
        let folder = PathBuf::from(folder);
        // (never on the account of whoever runs the tests)
        let home = std::env::var_os("HOME").map(PathBuf::from);
        assert!(
            folder.starts_with(std::env::temp_dir()) && home == Some(folder.join("home")),
            "{CHILD} is for the test itself to set"
        );
        let host = Host::everywhere("use");
        std::os::unix::fs::symlink(host.root.join("bin"), folder.join("bin"))
            .expect("its programs");
        steps(&host);
        return;
    }
    let folder = std::env::temp_dir().join(format!(
        "use-{}-{}",
        test.replace("::", "-"),
        std::process::id()
    ));
    let home = folder.join("home");
    std::fs::create_dir_all(&home).expect("a home folder");
    let run = Command::new(std::env::current_exe().expect("the test program"))
        .args([test, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD, &folder)
        .env(crate::fits_check::FONTS, crate::fits_check::fonts_folder())
        .env("PATH", folder.join("bin"))
        .env("TMPDIR", &folder)
        .env("USER", "lea")
        .env("LANGUAGE", "en")
        .env("LC_ALL", "C.UTF-8")
        .env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_DATA_HOME", home.join(".local/share"))
        .env("XDG_STATE_HOME", home.join(".local/state"))
        .env("XDG_CACHE_HOME", home.join(".cache"))
        .env("XDG_RUNTIME_DIR", &folder)
        .env("DBUS_SESSION_BUS_ADDRESS", "unix:path=/nonexistent")
        .env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .stdin(Stdio::null())
        .output()
        .expect("the test program runs");
    let _ = std::fs::remove_dir_all(&folder);
    // (cargo shows it when the test fails)
    eprint!("{}", String::from_utf8_lossy(&run.stderr));
    assert!(run.status.success(), "{test} failed: see above");
}

/// The programs of the system that the windows start
const PROGRAMS: &str = "\
    blkid busctl cosmic-files cosmic-osd cosmic-randr cosmic-screenshot \
    cosmic-settings cosmic-store cosmic-term curl date df findmnt flatpak \
    fwupdmgr gdbus getent gio gsettings journalctl kdeconnect-cli \
    kdeconnect-sms kill locale loginctl lpstat lsblk lspci mokutil nmcli \
    notify-send nvidia-smi orca pkcheck pkexec pkill restic rpm-ostree \
    sterenn-ai-assistant sterenn-backup sterenn-capsule sterenn-clean \
    sterenn-dev-containers sterenn-docs sterenn-downloads sterenn-notify \
    sterenn-parental-controls sterenn-report-bug sterenn-sky \
    sterenn-switch-user sterenn-system-info sterenn-tools sterenn-tour \
    sterenn-updates systemctl systemd-detect-virt systemd-inhibit \
    systemd-run timedatectl timeout ujust update-desktop-database upower \
    xdg-open";

/// Gives the system every program the windows start: each one says nothing
/// and does well, unless `gives` says otherwise after it. Its accounts are
/// /etc/passwd's, with one administrator, the person: Léa
pub fn gives_all(host: &Host) {
    for name in PROGRAMS.split_whitespace() {
        gives(host, name, "");
    }
    host.write("/etc/passwd", "lea:x:1000:1000:Léa:/home/lea:/bin/bash\n");
    host.write("/etc/group", "wheel:x:10:lea\n");
    let etc = host.root.join("etc");
    gives(
        host,
        "getent",
        &format!(
            r#"[ -n "$2" ] || exec cat "{0}/$1"
               grep -E "^($2|[^:]*:[^:]*:$2):" "{0}/$1" || exit 2"#,
            etc.display()
        ),
    );
}

/// Takes one away: the system does not have it
pub fn takes(host: &Host, name: &str) {
    let _ = std::fs::remove_file(host.root.join("bin").join(name));
}

pub fn takes_all(host: &Host) {
    for name in PROGRAMS.split_whitespace() {
        takes(host, name);
    }
}

/// The account again as it was made, its files gone
pub fn forgets() {
    let home = std::env::var_os("HOME").map(PathBuf::from).expect("a home");
    assert!(home.starts_with(std::env::temp_dir()), "not a test's home");
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).expect("a home folder");
}

/// Gives the system a program: `script` runs after its name and arguments
/// are noted (Host::calls)
pub fn gives(host: &Host, name: &str, script: &str) {
    use std::os::unix::fs::PermissionsExt;
    host.program(name, script);
    // (started by its name alone too, without host::program)
    let file = host.root.join("bin").join(name);
    let text = std::fs::read_to_string(&file).expect("the program");
    std::fs::write(&file, format!("#!/bin/sh\nPATH=/usr/bin:/bin\n{text}")).expect("the program");
    std::fs::set_permissions(&file, PermissionsExt::from_mode(0o755)).expect("the program");
}

/// What the window still does after this long goes on beside the person
const LASTS: Duration = Duration::from_millis(400);

/// How many times `waits` lasts, for what comes by itself
pub const LATE: usize = 40;

/// How high COSMIC's header bar is
const HEADER: f32 = 48.0;

/// How many places of a row of tabs are pressed: as many as the most tabs a
/// page has
const TABS: usize = 5;

/// The place of the tab `nth` (from 0) of `count`, as wide as the others
fn tab(tabs: &Rectangle, nth: usize, count: usize) -> Rectangle {
    let width = tabs.width / count as f32;
    Rectangle {
        x: tabs.x + nth as f32 * width,
        width,
        ..*tabs
    }
}

/// What a window's messages are, its own and libcosmic's
type Told<A> = cosmic::Action<<A as cosmic::Application>::Message>;
/// What it asks of the system that shows it, these messages among them
type Asked<A> = Action<Told<A>>;

/// Runs what the window does in the background on the test's own thread,
/// while the test waits. What still runs when the window goes is left there
struct Here(Option<tokio::runtime::Runtime>);

impl Here {
    fn runtime(&self) -> &tokio::runtime::Runtime {
        self.0.as_ref().expect("a runtime")
    }
}

impl Drop for Here {
    fn drop(&mut self) {
        if let Some(runtime) = self.0.take() {
            runtime.shutdown_background();
        }
    }
}

impl Executor for Here {
    fn new() -> Result<Self, std::io::Error> {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| Self(Some(runtime)))
    }

    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        self.runtime().spawn(future);
    }

    fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime().block_on(future)
    }

    fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.runtime().enter();
        f()
    }
}

#[derive(Default)]
struct Clipboard(Option<String>);

impl clipboard::Clipboard for Clipboard {
    fn read(&self, _: clipboard::Kind) -> Option<String> {
        self.0.clone()
    }

    fn write(&mut self, _: clipboard::Kind, contents: String) {
        self.0 = Some(contents);
    }
}

/// A text or a control of the window, where it shows
#[derive(Clone, Debug)]
pub struct Shown {
    pub words: String,
    pub at: Rectangle,
    /// The scroll area around it: it may be out of it
    pub within: Option<Rectangle>,
    pub id: Option<Id>,
    /// Whether the keyboard is on it
    pub focused: bool,
    /// A field to type in
    pub field: bool,
    /// Greyed out: it takes no click
    pub disabled: bool,
    /// In the header bar or the menu at the side: on every page
    pub around: bool,
}

impl Shown {
    fn new(words: &str, id: Option<&Id>, at: Rectangle) -> Self {
        Shown {
            words: words.to_owned(),
            at,
            within: None,
            id: id.cloned(),
            focused: false,
            field: false,
            disabled: false,
            around: false,
        }
    }

    /// How far its page scrolls to show it (0: it shows)
    fn hidden_by(&self) -> f32 {
        let Some(within) = self.within else {
            return 0.0;
        };
        let (top, bottom) = (self.at.y, self.at.y + self.at.height);
        if bottom > within.y + within.height {
            bottom - (within.y + within.height)
        } else if top < within.y {
            top - within.y
        } else {
            0.0
        }
    }
}

/// Goes through the window and notes its texts, then its controls
#[derive(Default)]
struct Look {
    texts: Vec<Shown>,
    controls: Vec<Shown>,
    /// How many there were before the part just gone through
    before: (usize, usize),
    /// The menus at the side and the tabs: one control for all their entries
    menus: Vec<Rectangle>,
    /// The scroll areas: what they hold, how far it moved, where it shows
    areas: Vec<(Rectangle, Vector, Rectangle)>,
    /// The switches and the tick boxes
    switches: Vec<Shown>,
}

impl Operation for Look {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let before = (self.texts.len(), self.controls.len());
        operate(self);
        self.before = before;
    }

    fn text(&mut self, id: Option<&Id>, bounds: Rectangle, words: &str) {
        self.texts.push(Shown::new(words, id, bounds));
    }

    fn focusable(&mut self, id: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        let mut control = Shown::new("", id, bounds);
        control.focused = state.is_focused();
        self.controls.push(control);
    }

    fn text_input(&mut self, _id: Option<&Id>, _bounds: Rectangle, _state: &mut dyn TextInput) {
        if let Some(control) = self.controls.last_mut() {
            control.field = true;
        }
    }

    fn custom(&mut self, _id: Option<&Id>, bounds: Rectangle, _state: &mut dyn Any) {
        self.menus.push(bounds);
    }

    /// (called after what the area holds)
    fn scrollable(
        &mut self,
        _id: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        moved: Vector,
        _state: &mut dyn Scrollable,
    ) {
        self.areas.push((content, moved, bounds));
        let (texts, controls) = self.before;
        for shown in self.texts[texts..]
            .iter_mut()
            .chain(&mut self.controls[controls..])
        {
            shown.at = shown.at - moved;
            shown.within = Some(match shown.within {
                Some(inner) => (inner - moved).intersection(&bounds).unwrap_or_default(),
                None => bounds,
            });
        }
    }
}

/// A person in front of a window
pub struct Person<A: cosmic::Application> {
    pub window: Cosmic<A>,
    cache: Option<Cache>,
    renderer: cosmic::Renderer,
    size: Size,
    pointer: Point,
    clipboard: Clipboard,
    runtime: Runtime<Here, mpsc::UnboundedSender<Asked<A>>, Asked<A>>,
    told: mpsc::UnboundedReceiver<Asked<A>>,
    /// What the window has under way in the background: each one holds this
    work: Arc<()>,
    /// How many of them still ran after a long wait
    lasting: usize,
    /// How many messages the window gave its app
    messages: usize,
    closed: bool,
}

impl<A: cosmic::Application> Person<A>
where
    A::Message: Send + 'static,
{
    /// Opens the window, `width` × `height`
    pub fn opens(flags: A::Flags, (width, height): (f32, f32)) -> Self {
        crate::fits_check::load_fonts();
        let here = Here::new().expect("a runtime");
        let renderer = here
            .block_on(cosmic::Renderer::new(
                cosmic::font::default(),
                Pixels(14.0),
                Some("tiny-skia"),
            ))
            .expect("a renderer with no screen");
        let (sender, told) = mpsc::unbounded();
        let mut core = cosmic::app::Core::default();
        let id = window::Id::RESERVED;
        core.set_main_window_id(Some(id));
        let runtime = Runtime::new(here, sender);
        let (app, first) = runtime.enter(|| A::init(core, flags));
        let mut person = Person {
            window: Cosmic::new(app),
            cache: Some(Cache::default()),
            renderer,
            size: Size::new(width, height),
            pointer: Point::ORIGIN,
            clipboard: Clipboard::default(),
            runtime,
            told,
            work: Arc::default(),
            lasting: 0,
            messages: 0,
            closed: false,
        };
        person.starts(first);
        person.listen();
        let size = person.size;
        for event in [
            window::Event::Opened {
                position: None,
                size,
            },
            window::Event::Resized(size),
            window::Event::Focused,
        ] {
            person.happens(Event::Window(event));
        }
        person.settles();
        person
    }

    /// What the window listens to, once its state changed
    fn listen(&mut self) {
        let window = &self.window;
        let recipes = subscription::into_recipes(
            self.runtime
                .enter(|| window.subscription())
                .map(Action::Output),
        );
        self.runtime.track(recipes);
    }

    /// Builds the window as it stands, runs `with` in it, and keeps its state
    fn show<R>(
        &mut self,
        with: impl FnOnce(
            &mut UserInterface<'_, Told<A>, cosmic::Theme, cosmic::Renderer>,
            &mut cosmic::Renderer,
            &mut Clipboard,
        ) -> R,
    ) -> R {
        let mut ui = UserInterface::build(
            self.window.view(window::Id::RESERVED),
            self.size,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        let result = with(&mut ui, &mut self.renderer, &mut self.clipboard);
        self.cache = Some(ui.into_cache());
        result
    }

    /// Gives the window an event, then what it says of it to its app, and
    /// draws it again
    fn happens(&mut self, event: Event) -> Interaction {
        if self.closed {
            return Interaction::None;
        }
        let cursor = Cursor::Available(self.pointer);
        let mut messages = Vec::new();
        let theme = cosmic::theme::active();
        let style = Style::default();
        let (status, pointer) = self.show(|ui, renderer, clipboard| {
            let events = std::slice::from_ref(&event);
            let (_, statuses) = ui.update(events, cursor, renderer, clipboard, &mut messages);
            let drawn = Event::Window(window::Event::RedrawRequested(Instant::now()));
            let (state, _) = ui.update(&[drawn], cursor, renderer, clipboard, &mut messages);
            ui.draw(renderer, &theme, &style, cursor);
            let pointer = match state {
                State::Updated {
                    mouse_interaction, ..
                } => mouse_interaction,
                State::Outdated => Interaction::None,
            };
            (statuses[0], pointer)
        });
        self.runtime.broadcast(subscription::Event::Interaction {
            window: window::Id::RESERVED,
            event,
            status,
        });
        for message in messages {
            self.messages += 1;
            self.tells(message);
        }
        pointer
    }

    /// Gives its app a message, and starts what it answers
    fn tells(&mut self, message: Told<A>) {
        if self.closed {
            return;
        }
        let window = &mut self.window;
        let runtime = &self.runtime;
        let next = catch_unwind(AssertUnwindSafe(|| {
            runtime.enter(|| window.update(message))
        }));
        let next = match next {
            Ok(next) => next,
            Err(end) if end.is::<Quit>() => {
                self.closed = true;
                return;
            }
            Err(end) => resume_unwind(end),
        };
        self.starts(next);
        self.listen();
    }

    /// Starts what the window does in the background
    fn starts(&mut self, task: cosmic::iced::Task<Told<A>>) {
        if let Some(stream) = task::into_stream(task) {
            let work = Arc::clone(&self.work);
            let stream = stream.inspect(move |_| {
                let _held = &work;
            });
            self.runtime.run(stream.boxed());
        }
    }

    /// Lets the window work until it has nothing left to do, or only what
    /// lasts, such as the time a toast shows
    fn settles(&mut self) {
        let start = Instant::now();
        loop {
            let told = &mut self.told;
            let next = self.runtime.block_on(async {
                tokio::time::timeout(Duration::from_millis(1), told.next())
                    .await
                    .ok()
                    .flatten()
            });
            if let Some(action) = next {
                self.acts(action);
                continue;
            }
            let working = Arc::strong_count(&self.work) - 1;
            if working <= self.lasting || start.elapsed() > LASTS {
                self.lasting = working;
                return;
            }
        }
    }

    /// What a window asks of the system that shows it
    fn acts(&mut self, action: Asked<A>) {
        match action {
            Action::Output(message) => self.tells(message),
            Action::Widget(operation) => {
                let mut current = Some(operation);
                while let Some(mut operation) = current.take() {
                    self.show(|ui, renderer, _| ui.operate(renderer, operation.as_mut()));
                    if let Outcome::Chain(next) = operation.finish() {
                        current = Some(next);
                    }
                }
            }
            Action::Clipboard(clip::Action::Write { contents, .. }) => {
                self.clipboard.0 = Some(contents);
            }
            Action::Clipboard(clip::Action::Read { channel, .. }) => {
                let _ = channel.send(self.clipboard.0.clone());
            }
            Action::Window(windows::Action::Close(_)) | Action::Exit => self.closed = true,
            _ => {}
        }
    }

    /// Whether the window closed, by itself or at the person's request
    pub fn left(&self) -> bool {
        self.closed
    }

    /// The entries of the menu at the side, which is one control
    fn menu(&self, look: &Look) -> Vec<Shown> {
        let menu = look.menus.iter().find(|menu| menu.height > menu.width);
        let (Some(menu), Some(model)) = (menu, self.window.app.nav_model()) else {
            return Vec::new();
        };
        // (as style::side_menu draws them)
        let (height, space) = (32.0, f32::from(cosmic::theme::spacing().space_xxs));
        let mut place = Rectangle { height, ..*menu };
        let mut entries = Vec::new();
        for (nth, id) in model.iter().enumerate() {
            if nth > 0 && model.divider_above(id).unwrap_or_default() {
                place.y += 1.0 + space;
            }
            let mut entry = Shown::new(model.text(id).unwrap_or_default(), None, place);
            entry.around = true;
            entries.push(entry);
            place.y += height + space;
        }
        entries
    }

    /// The window's pixels, as it is drawn: four bytes each, line after line
    pub fn pixels(&mut self) -> Vec<u8> {
        let (theme, size) = (cosmic::theme::active(), self.size);
        let cursor = Cursor::Available(self.pointer);
        let on = theme.cosmic().on_bg_color();
        let style = Style {
            icon_color: on.into(),
            text_color: on.into(),
            scale_factor: 1.0,
        };
        let back = theme.cosmic().bg_color().into();
        let (width, height) = (size.width as u32, size.height as u32);
        self.show(|ui, renderer, clipboard| {
            // (what lies over the page is only drawn after an update)
            let drawn = Event::Window(window::Event::RedrawRequested(Instant::now()));
            let _ = ui.update(&[drawn], cursor, renderer, clipboard, &mut Vec::new());
            ui.draw(renderer, &theme, &style, cursor);
            renderer.screenshot(Size::new(width, height), 1.0, back)
        })
    }

    /// Draws the window in a picture (.ppm), to look at while writing a test
    pub fn draws(&mut self, file: &str) {
        let (width, height, pixels) = (self.size.width, self.size.height, self.pixels());
        let mut picture = format!("P6 {width} {height} 255\n").into_bytes();
        picture.extend(pixels.chunks(4).flat_map(|pixel| &pixel[..3]));
        std::fs::write(file, picture).expect("a picture");
    }

    pub fn messages(&self) -> usize {
        self.messages
    }

    /// Everything the mouse can press, by name: the entries of the menu, the
    /// tabs, the buttons, the fields and the switches. "? 3" is the third one
    /// that has neither a text nor a name
    pub fn all_controls(&mut self) -> Vec<Shown> {
        let look = self.look();
        self.controls_of(look)
    }

    fn controls_of(&self, look: Look) -> Vec<Shown> {
        let mut all = self.menu(&look);
        let tabs = look.menus.iter().filter(|menu| menu.width > menu.height);
        for tabs in tabs {
            for nth in 0..TABS {
                let name = format!("Tab {}", nth + 1);
                all.push(Shown::new(&name, None, tab(tabs, nth, TABS)));
            }
        }
        let Look {
            texts,
            controls,
            menus,
            mut switches,
            ..
        } = look;
        // (a tick box in a button is the button's own mark)
        switches.retain(|switch| {
            !controls
                .iter()
                .any(|control| control.at.contains(switch.at.center()))
        });
        let mut unnamed = 0;
        for mut control in controls.into_iter().chain(switches) {
            if menus.contains(&control.at) {
                continue;
            }
            control.around = control.at.y + control.at.height <= HEADER;
            if control.words.is_empty() {
                let inside = texts
                    .iter()
                    .find(|text| control.at.contains(text.at.center()));
                match inside {
                    _ if control.field => "a field".clone_into(&mut control.words),
                    Some(text) => control.words.clone_from(&text.words),
                    None => {
                        unnamed += 1;
                        control.words = format!("? {unnamed}");
                    }
                }
            }
            all.push(control);
        }
        // Two of the same name: the second one is "Name (2)"
        let mut seen = HashMap::new();
        for control in &mut all {
            let count = seen.entry(control.words.clone()).or_insert(0);
            *count += 1;
            if *count > 1 {
                control.words = format!("{} ({count})", control.words);
            }
        }
        all
    }

    /// What the window says, then all it offers
    pub fn screen(&mut self) -> (Vec<String>, Vec<Shown>) {
        let look = self.look();
        let says = look.texts.iter().map(|text| text.words.clone()).collect();
        (says, self.controls_of(look))
    }

    /// Presses a control of `all_controls`, unless the pointer says that it
    /// takes no click (false). In a field, types a word too
    pub fn presses_named(&mut self, name: &str) -> bool {
        let find = |person: &mut Self| {
            person
                .all_controls()
                .into_iter()
                .find(|control| control.words == name)
        };
        // (it may come just after, from what the window listens to)
        let control = (0..LATE)
            .find_map(|_| find(self).or_else(|| self.waits()))
            .unwrap_or_else(|| panic!("no “{name}” to press"));
        let control = self.brings(control, |person| find(person));
        let place = control.at.center();
        match self.moves_to(place) {
            Interaction::Pointer => self.clicks_at(place),
            Interaction::Text => {
                self.clicks_at(place);
                self.types("moon");
            }
            _ => return false,
        }
        true
    }

    /// Clicks the `nth` of the `of` tabs in a row of tabs, the first row from
    /// the top being 1: their texts are not among the window's
    pub fn clicks_tab(&mut self, row: usize, nth: usize, of: usize) {
        let mut rows = self.look().menus;
        rows.retain(|menu| menu.width > menu.height);
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        let tabs = rows.get(row - 1).expect("a row of tabs");
        self.clicks_at(tab(tabs, nth - 1, of).center());
    }

    /// Whether `control` is for typing, as the pointer says over it (a field
    /// of several lines says so to nobody else)
    pub fn is_typed_in(&mut self, control: &Shown) -> bool {
        control.field || self.moves_to(control.at.center()) == Interaction::Text
    }

    fn look(&mut self) -> Look {
        self.show(|ui, renderer, _| {
            let mut look = Look::default();
            ui.operate(renderer, &mut look);
            // The names in the accessibility tree, for the controls that show
            // a picture only
            let read = ui.a11y_nodes(Cursor::Unavailable);
            for node in read.root().iter().chain(read.children()) {
                let role = format!("{:?}", node.node().role());
                if matches!(role.as_str(), "Switch" | "CheckBox" | "RadioButton")
                    && let Some(at) = node.node().bounds()
                {
                    let at = Rectangle::new(
                        Point::new(at.x0 as f32, at.y0 as f32),
                        Size::new((at.x1 - at.x0) as f32, (at.y1 - at.y0) as f32),
                    );
                    let mut switch = Shown::new(node.node().label().unwrap_or_default(), None, at);
                    switch.disabled = node.node().is_disabled();
                    let area = look
                        .areas
                        .iter()
                        .find(|(content, ..)| content.contains(at.center()));
                    if let Some((_, moved, bounds)) = area {
                        switch.at = at - *moved;
                        switch.within = Some(*bounds);
                    }
                    look.switches.push(switch);
                    continue;
                }
                let control = look.controls.iter_mut().find(|control| {
                    control
                        .id
                        .as_ref()
                        .is_some_and(|id| *node.id() == id.clone().into())
                });
                if let Some(control) = control {
                    control.disabled = node.node().is_disabled();
                    control.words = node.node().label().unwrap_or_default().to_owned();
                }
            }
            look
        })
    }

    /// Every text of the window, in its order
    pub fn texts(&mut self) -> Vec<String> {
        self.look()
            .texts
            .into_iter()
            .map(|text| text.words)
            .collect()
    }

    /// The text shown, or the control of that name
    fn find(&mut self, words: &str) -> Option<Shown> {
        let look = self.look();
        look.texts
            .into_iter()
            .chain(look.controls)
            .find(|shown| shown.words == words)
    }

    /// Whether `words` shows
    pub fn shows(&mut self, words: &str) -> bool {
        self.find(words).is_some()
    }

    /// Waits for `words` to show: a text, or a control of that name
    pub fn sees(&mut self, words: &str) -> Shown {
        let start = Instant::now();
        loop {
            if let Some(shown) = self.find(words) {
                return shown;
            }
            assert!(
                start.elapsed() < PATIENCE,
                "“{words}” does not show. The window says: {:#?}",
                self.texts()
            );
            self.waits::<()>();
        }
    }

    /// Waits until `done`
    pub fn until(&mut self, mut done: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < PATIENCE, "{:#?}", self.texts());
            self.waits::<()>();
        }
    }

    /// Waits a little (and gives nothing)
    pub fn waits<T>(&mut self) -> Option<T> {
        self.runtime
            .block_on(async { tokio::time::sleep(Duration::from_millis(10)).await });
        self.settles();
        None
    }

    /// Clicks on `words`, wherever it shows, further down the page too
    pub fn clicks(&mut self, words: &str) {
        let shown = self.sees(words);
        let shown = self.brings(shown, |person| person.find(words));
        self.clicks_at(shown.at.center());
    }

    /// Clicks on the `words` of the row that says `row`
    pub fn clicks_in(&mut self, row: &str, words: &str) {
        let beside = move |person: &mut Self| {
            let at = person.find(row)?.at.center().y;
            let away = |shown: &Shown| (shown.at.center().y - at).abs();
            let mut all = person.look().controls;
            all.retain(|control| control.words == words);
            all.into_iter()
                .min_by(|one, other| away(one).total_cmp(&away(other)))
        };
        self.sees(row);
        self.sees(words);
        let shown = beside(self).expect("a control in the row");
        let shown = self.brings(shown, beside);
        self.clicks_at(shown.at.center());
    }

    /// Clicks the first button of the message at the bottom of the window (its
    /// Undo). What a message says is not among the window's texts
    pub fn clicks_in_message(&mut self) {
        let controls = self.all_controls();
        let (across, height) = ((self.size.width / 12.0) as u16, self.size.height);
        let place = (1..9_u16)
            .flat_map(|up| (1..across).map(move |along| (along, up)))
            .map(|(along, up)| Point::new(f32::from(along) * 12.0, height - f32::from(up) * 10.0))
            .filter(|place| !controls.iter().any(|control| control.at.contains(*place)))
            .find(|place| self.moves_to(*place) == Interaction::Pointer)
            .expect("a message with a button");
        self.clicks_at(place);
    }

    /// Scrolls until `shown` shows
    fn brings(&mut self, mut shown: Shown, find: impl Fn(&mut Self) -> Option<Shown>) -> Shown {
        for _ in 0..50 {
            let over = shown.hidden_by();
            if over == 0.0 {
                break;
            }
            self.moves_to(shown.within.unwrap_or_default().center());
            self.happens(Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Pixels {
                    x: 0.0,
                    y: -over - over.signum() * 24.0,
                },
            }));
            self.settles();
            let Some(moved) = find(self) else {
                break;
            };
            shown = moved;
        }
        shown
    }

    pub fn moves_to(&mut self, place: Point) -> Interaction {
        self.pointer = place;
        self.happens(Event::Mouse(mouse::Event::CursorMoved { position: place }))
    }

    pub fn clicks_at(&mut self, place: Point) {
        self.moves_to(place);
        self.settles();
        let left = mouse::Button::Left;
        self.happens(Event::Mouse(mouse::Event::ButtonPressed(left)));
        self.settles();
        self.happens(Event::Mouse(mouse::Event::ButtonReleased(left)));
        self.settles();
    }

    /// Clicks in the first field of the window (its search)
    pub fn clicks_field(&mut self) {
        let field = self.look().controls.into_iter().find(|it| it.field);
        self.clicks_at(field.expect("a field").at.center());
    }

    /// Clicks in the field whose label is `label` (over it, or before it),
    /// then types `words`
    pub fn fills(&mut self, label: &str, words: &str) {
        let label = self.sees(label).at;
        let away = |field: &Shown| {
            let (x, y) = (field.at.x - label.x, field.at.y + field.at.height - label.y);
            if x < -1.0 || y < 0.0 {
                f32::MAX
            } else {
                x + 10.0 * y
            }
        };
        let field = self
            .look()
            .controls
            .into_iter()
            .filter(|control| control.field)
            .min_by(|one, other| away(one).total_cmp(&away(other)))
            .expect("a field");
        self.clicks_at(field.at.center());
        self.types(words);
    }

    /// Types `words`, one key after the other
    pub fn types(&mut self, words: &str) {
        for letter in words.chars() {
            let text = letter.to_string();
            let key = Key::Character(text.as_str().into());
            self.key(key, Modifiers::empty(), Some(&text));
        }
    }

    /// A shortcut, such as Ctrl + Z
    pub fn presses_letter(&mut self, modifiers: Modifiers, letter: &str) {
        self.key(Key::Character(letter.into()), modifiers, None);
    }

    pub fn presses(&mut self, key: Named) {
        self.presses_with(Modifiers::empty(), key);
    }

    pub fn presses_with(&mut self, modifiers: Modifiers, key: Named) {
        let text = match key {
            Named::Enter => Some("\r"),
            Named::Tab => Some("\t"),
            Named::Escape => Some("\u{1b}"),
            Named::Backspace => Some("\u{8}"),
            _ => None,
        };
        self.key(Key::Named(key), modifiers, text);
    }

    fn key(&mut self, key: Key, modifiers: Modifiers, text: Option<&str>) {
        let physical_key =
            keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified);
        let location = Location::Standard;
        self.happens(Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key.clone(),
            physical_key,
            location,
            modifiers,
            text: text.map(Into::into),
            repeat: false,
        }));
        self.settles();
        self.happens(Event::Keyboard(keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location,
            modifiers,
        }));
        self.settles();
    }
}
