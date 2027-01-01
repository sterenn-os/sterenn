#![allow(dead_code)] // each window's tests use the part they need
//! For the tests of each window: lays out the whole window (header bar,
//! menu, page and dialog) with no screen and lists what does not fit there.
//! Our rules, at the window's default size and in every language
//! (docs/interface.md): no page scrolls, no text is cut, a row's caption
//! takes one line. Texts take their real width: the fonts are libcosmic's
//! own copy of Open Sans, the one the apps carry.

use cosmic::ApplicationExt;
use cosmic::iced::advanced::renderer::{Headless, Style};
use cosmic::iced::advanced::text::{
    Alignment, Ellipsize, LineHeight, Paragraph, Shaping, Text, Wrapping,
};
use cosmic::iced::advanced::widget::operation::{Focusable, Scrollable};
use cosmic::iced::advanced::widget::{Id, Operation};
use cosmic::iced::alignment::Vertical;
use cosmic::iced::mouse::Cursor;
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Pixels, Rectangle, Size, Vector};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use sterenn_apps::i18n;

#[path = "closer_check.rs"]
mod closer;

/// Set in the processes `each_language` starts: the language, whether the
/// account is an administrator's, and the folder of the fonts
const CHILD: &str = "STERENN_FITS_LANGUAGE";
const ADMIN: &str = "STERENN_FITS_ADMIN";
pub const FONTS: &str = "STERENN_FITS_FONTS";
/// Set by who wants the pictures of the screens too (Containerfile.helpers):
/// the folder that gets them, and the library that stops the clock
/// (fixed_clock.c), for the same picture whatever the day
const PICTURES: &str = "STERENN_SCREENS";
const CLOCK: &str = "STERENN_SCREENS_CLOCK";
/// The languages of the pictures: one for each theme, dark and light
const DARK: &str = "en";
const LIGHT: &str = "fr";
/// Pictures of the same screen at most (the sky has one for each evening)
const TIMES: usize = 4;

/// The captions that keep two lines: what they say is worth it (safety,
/// a state that the person reads once). As in the code, with the places of
/// their values
const TWO_LINES: &[&str] = &[
    "Security fixes no longer arrive by themselves.",
    "Update Sterenn OS here to keep the link.",
    "No company calls you to fix your computer. If a stranger asks for the ID or the password, hang up.",
    "It starts again by itself the next time the drive is plugged in.",
    "This computer’s disk may be failing. Earlier copies may still have what is missing.",
    "{} left on “{}”: free up room on it, or choose a bigger drive.",
    "Start a new backup: a first copy is made again, and the damaged copies stay on the drive, set aside.",
    "Set it up again with the same drive and password: the copies already on it are kept.",
    "{when}, the computer’s clock was found set to a later date. Time used under that date: {list}.",
    "{when}, the computer’s clock was found set to an earlier date. Time used under that date: {list}.",
    "Ask a parent to allow {} for this mission.",
];

/// Whether `words` is one of them, in the language shown
fn keeps_two_lines(words: &str) -> bool {
    TWO_LINES.iter().any(|text| {
        let mut rest = words;
        sterenn_apps::i18n::tr(text)
            .split('{')
            .map(|part| part.split_once('}').map_or(part, |(_, after)| after))
            .all(|part| match rest.split_once(part) {
                Some((_, after)) => {
                    rest = after;
                    true
                }
                None => false,
            })
    })
}

/// libcosmic's folder of Open Sans, from cargo's list of the packages built
/// for this computer
pub fn fonts_folder() -> PathBuf {
    let platform = format!("{}-unknown-linux-gnu", std::env::consts::ARCH);
    let listed = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--offline", "--locked"])
        .args(["--filter-platform", &platform, "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .output()
        .expect("cargo metadata runs");
    let listed: serde_json::Value =
        serde_json::from_slice(&listed.stdout).expect("cargo metadata's list");
    let manifest = listed["packages"]
        .as_array()
        .and_then(|packages| {
            packages
                .iter()
                .find(|package| package["name"] == "libcosmic")
        })
        .and_then(|package| package["manifest_path"].as_str())
        .expect("libcosmic in cargo's list");
    Path::new(manifest).with_file_name("res").join("open-sans")
}

/// Loads the fonts once in this process
pub fn load_fonts() {
    static LOADED: OnceLock<()> = OnceLock::new();
    LOADED.get_or_init(|| {
        let folder = std::env::var_os(FONTS).map_or_else(fonts_folder, PathBuf::from);
        let mut fonts = cosmic::iced::advanced::graphics::text::font_system()
            .write()
            .expect("the font system");
        for entry in std::fs::read_dir(&folder)
            .expect("libcosmic's fonts")
            .flatten()
        {
            if entry.path().extension().is_some_and(|ext| ext == "ttf") {
                let bytes = std::fs::read(entry.path()).expect("a font");
                fonts.load_font(Cow::Owned(bytes));
            }
        }
        let has = fonts.db().faces().any(|face| {
            face.families
                .iter()
                .any(|(family, _)| family == "Open Sans")
        });
        assert!(has, "no Open Sans in {}", folder.display());
    });
}

/// The apps' texts of one line: how high it is, and the size of its letters
/// (style.rs: captions, a row's title and the body text, COSMIC's: the
/// buttons, its keys' names, its default)
const LINES: &[(f32, f32)] = &[
    (
        sterenn_apps::style::CAPTION_LINE,
        sterenn_apps::style::CAPTION,
    ),
    (21.0, 14.0),
    (20.0, 14.0),
    (17.0, 12.0),
    (19.6, 14.0),
];

/// How wide `words` are on one line. In the regular weight: a title, in
/// semibold, is about 5% wider.
fn width_of(words: &str, size: f32) -> f32 {
    type Drawn = <cosmic::Renderer as cosmic::iced::advanced::text::Renderer>::Paragraph;
    Drawn::with_text(Text {
        content: words,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: LineHeight::default(),
        font: cosmic::font::default(),
        align_x: Alignment::Default,
        align_y: Vertical::Top,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
        ellipsize: Ellipsize::None,
    })
    .min_bounds()
    .width
}

/// What the keyboards of the language shown write on a key, for a text that
/// is its English name alone. The tour names every key
fn key_name(words: &str) -> Option<String> {
    let code = i18n::language()?;
    let (_, po) = i18n::TOUR.languages.iter().find(|(it, _)| *it == code)?;
    ["Ctrl", "Enter", "Escape", "Shift", "Space"]
        .contains(&words)
        .then(|| i18n::parse_po(po))?
        .into_iter()
        .find_map(|(key, name)| (key == words && name != words).then_some(name))
}

/// Whether `words` are a page's title: libcosmic's title3, one line as high
/// as two of a caption, which only has two when its words need them
pub fn is_title(bounds: Rectangle, words: &str) -> bool {
    let caption = sterenn_apps::style::CAPTION;
    (bounds.height - 36.0).abs() < 0.1 && width_of(words, caption) <= bounds.width
}

/// Whether the text just met before a page's title is its link back up: where
/// style::up_link and style::below_up_link put it
fn leads_up(above: Rectangle, title: Rectangle) -> bool {
    let is = |value: f32, wanted: f32| (value - wanted).abs() < 0.1;
    is(above.height, 20.0) && is(title.y - above.y, 44.0) && above.x < title.x
}

#[derive(Default)]
struct Find {
    wrong: Vec<String>,
    /// The text just met: a row's title, when a caption comes under it
    above: Option<Rectangle>,
    /// The part of the window around the text (a button), and the one just
    /// met, for what it holds
    room: Option<Rectangle>,
    next: Option<Rectangle>,
    /// Whether the page's title has the link back up above it
    /// (style::up_link). None: no title yet
    way_up: Option<bool>,
    /// How far down the window that title is
    title_at: f32,
    /// How large the window is, when it has little room: a page may scroll
    /// there, and a caption take several lines
    small: Option<Size>,
    /// What it does not show
    away: Vec<String>,
    /// How many of these and of the texts there were before the part just
    /// gone through
    before: (usize, usize),
    texts: Vec<closer::Written>,
}

impl Find {
    /// A part of a window with little room
    fn reaches(&mut self, bounds: Rectangle, what: &str) {
        let Some(window) = self.small else {
            return;
        };
        let over =
            (bounds.x + bounds.width - window.width).max(bounds.y + bounds.height - window.height);
        if over > 1.0 {
            self.away
                .push(format!("{what} is out of reach by {over:.0} px"));
        }
    }
}

impl Operation for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let around = self.room;
        let before = (self.away.len(), self.texts.len());
        self.room = self.next.take().or(around);
        operate(self);
        (self.room, self.before) = (around, before);
    }

    fn container(&mut self, _id: Option<&Id>, bounds: Rectangle) {
        self.next = Some(bounds);
    }

    fn focusable(&mut self, _id: Option<&Id>, bounds: Rectangle, _state: &mut dyn Focusable) {
        self.reaches(bounds, "a control");
    }

    fn text(&mut self, _id: Option<&Id>, bounds: Rectangle, words: &str) {
        self.reaches(bounds, &format!("“{words}”"));
        self.texts.push(closer::Written {
            at: bounds,
            room: self.room,
            within: None,
            words: words.to_owned(),
        });
        if let Some(name) = key_name(words) {
            self.wrong
                .push(format!("“{words}” is the key “{name}” there"));
        }
        let above = self.above.replace(bounds);
        // (a dialog's title is the first text of the window)
        if let Some(above) = above.filter(|_| self.way_up.is_none() && is_title(bounds, words)) {
            self.way_up = Some(leads_up(above, bounds));
            self.title_at = bounds.y;
        }
        if let Some(room) = self.room
            && (bounds.y < room.y - 1.0 || bounds.y + bounds.height > room.y + room.height + 1.0)
        {
            self.wrong.push(format!(
                "“{words}” is cut ({:.0} px high in {:.0})",
                bounds.height, room.height
            ));
            return;
        }
        let is = |height: f32| (bounds.height - height).abs() < 0.1;
        let (line, caption) = (
            sterenn_apps::style::CAPTION_LINE,
            sterenn_apps::style::CAPTION,
        );
        let size = LINES.iter().find(|(height, _)| is(*height));
        // (lower than two lines, yet no line's height: two lines squeezed
        // in a button or a tile)
        let squeezed = (bounds.height < 2.0 * line).then_some(14.0);
        if let Some(size) = size.map(|(_, size)| *size).or(squeezed) {
            let needs = width_of(words, size);
            // (with little room, the end of a line may give way to "…")
            let room = if self.small.is_some() { 1.33 } else { 1.0 };
            if needs > bounds.width * room + 1.0 {
                self.wrong.push(format!(
                    "“{words}” is cut ({needs:.0} px in {:.0})",
                    bounds.width
                ));
            }
            return;
        }
        // On several lines, a word longer than a line is split
        let letters = if is((bounds.height / line).round() * line) {
            caption
        } else {
            14.0
        };
        let long = |word: &&str| {
            word.chars().count() as f32 * letters > bounds.width
                && width_of(word, letters) > bounds.width + 1.0
        };
        if let Some(word) = words.split_whitespace().find(long) {
            self.wrong.push(format!("“{word}” is split"));
        }
        if let Some(title) = above
            && [2.0, 3.0, 4.0].iter().any(|lines| is(lines * line))
            && title.height < 1.5 * line
            && (title.x - bounds.x).abs() < 0.1
            && bounds.y - (title.y + title.height) < 4.0
            && !(is(2.0 * line) && keeps_two_lines(words))
            && self.small.is_none()
        {
            self.wrong.push(format!(
                "“{words}” takes {:.0} lines ({:.0} px in {:.0})",
                bounds.height / line,
                width_of(words, caption),
                bounds.width
            ));
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        // (called after what the area holds, which it brings)
        self.away.truncate(self.before.0);
        for text in &mut self.texts[self.before.1..] {
            text.within.get_or_insert(bounds);
        }
        self.reaches(bounds, "a part that scrolls");
        let over = content_bounds.height - bounds.height;
        if over >= 1.0 && self.small.is_none() {
            // The page scrolls (style::page_frame and the menu pages), or a
            // part of it
            let page = id.is_some_and(|id| *id == Id::new(sterenn_apps::page_keys::PAGE));
            let what = if page { "the page" } else { "a part" };
            self.wrong.push(format!("{what} scrolls by {over:.0} px"));
        }
    }
}

/// libcosmic's border around the content of a window, and the width under which
/// a window is narrow (`Core::is_condensed_update`)
const BORDER: f32 = 7.0;
const NARROW: f32 = 648.0;

/// What does not fit in `app`'s window at `width` × `height`: one line for
/// each part whose content is taller than its room, each text cut, each
/// caption on more than one line
pub fn unfit<A: cosmic::Application>(app: &A, width: f32, height: f32) -> Vec<String> {
    screen(app, width, height, "The window").wrong
}

/// The same for the screen `what`, with its picture for who wants it. Once a
/// week, looks closer at it too (closer_check.rs)
fn screen<A: cosmic::Application>(app: &A, width: f32, height: f32, what: &str) -> Find {
    let mut find = as_it_is(app, width, height, what);
    if closer::looks() {
        let size = Size::new(width.min(closer::SMALL.0), height.min(closer::SMALL.1));
        let lines = unfit_narrow(app, size);
        find.wrong
            .extend(lines.iter().map(|line| format!("little room: {line}")));
    }
    find
}

fn as_it_is<A: cosmic::Application>(app: &A, width: f32, height: f32, what: &str) -> Find {
    let room = width - border(app, width);
    laid_out(app.view_main(), room, height, Kind::Whole(what))
}

/// libcosmic closes the side menu of a narrow window, which leaves room for
/// the border on that side. A window that no one resized does not know yet
/// that it is narrow
fn border<A: cosmic::Application>(app: &A, width: f32) -> f32 {
    if app.nav_model().is_none() && width < NARROW {
        BORDER
    } else {
        0.0
    }
}

/// What is cut or out of reach in a window with little room
pub fn unfit_narrow<A: cosmic::Application>(app: &A, size: Size) -> Vec<String> {
    let room = size.width - border(app, size.width);
    let find = laid_out(app.view_main(), room, size.height, Kind::Small);
    find.wrong.into_iter().chain(find.away).collect()
}

/// The same of some widgets alone
pub fn unfit_in<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    width: f32,
    height: f32,
) -> Vec<String> {
    laid_out(content, width, height, Kind::Part).wrong
}

/// What is laid out: the whole window, under its name, the same with little
/// room, or some widgets
enum Kind<'a> {
    Whole(&'a str),
    Small,
    Part,
}

fn laid_out<'a, M: 'a>(
    content: impl Into<cosmic::Element<'a, M>>,
    width: f32,
    height: f32,
    kind: Kind<'_>,
) -> Find {
    load_fonts();
    let mut renderer = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime")
        .block_on(cosmic::Renderer::new(
            cosmic::font::default(),
            Pixels(14.0),
            Some("tiny-skia"),
        ))
        .expect("a renderer with no screen");
    let size = Size::new(width, height);
    let mut ui = UserInterface::build(content, size, Cache::default(), &mut renderer);
    let mut find = Find {
        small: matches!(kind, Kind::Small).then_some(size),
        ..Find::default()
    };
    ui.operate(&renderer, &mut find);
    let Kind::Whole(what) = kind else {
        return find;
    };
    let language = std::env::var(CHILD).unwrap_or_default();
    let light = language == LIGHT;
    if let Some(file) = picture(what) {
        let theme = theme();
        let color = theme.cosmic().on_bg_color().into();
        let style = Style {
            icon_color: color,
            text_color: color,
            scale_factor: 1.0,
        };
        ui.draw(&mut renderer, &theme, &style, Cursor::Unavailable);
        let size = Size::new(width as u32, height as u32);
        let pixels = renderer.screenshot(size, 1.0, theme.cosmic().bg_color().into());
        image::RgbaImage::from_raw(size.width, size.height, pixels)
            .expect("a whole picture")
            .save(file)
            .expect("the picture of the screen");
    }
    if closer::looks() && [DARK, LIGHT].contains(&language.as_str()) {
        let texts = std::mem::take(&mut find.texts);
        let found = closer::drawn(&mut ui, &mut renderer, size, !light, &texts);
        find.wrong.extend(found);
    }
    find
}

/// The theme of the pictures in this process's language
pub fn theme() -> cosmic::Theme {
    if std::env::var(CHILD).is_ok_and(|language| language == LIGHT) {
        cosmic::Theme::light()
    } else {
        cosmic::Theme::dark()
    }
}

/// Where the picture of the screen `what` goes, if someone wants it:
/// <folder>/<app>/<screen>.<language>.webp, "-parent" after the language on
/// an administrator's account
fn picture(what: &str) -> Option<PathBuf> {
    static DONE: Mutex<BTreeMap<String, usize>> = Mutex::new(BTreeMap::new());
    let folder = PathBuf::from(std::env::var_os(PICTURES)?).join(env!("CARGO_PKG_NAME"));
    let language = std::env::var(CHILD).ok()?;
    if ![DARK, LIGHT].contains(&language.as_str()) {
        return None;
    }
    let plain = what.replace(|c: char| !c.is_alphanumeric() && !",().-".contains(c), " ");
    let mut name = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    // (several screens under the same words)
    let mut done = DONE.lock().expect("the names of the pictures");
    let times = done.entry(name.clone()).or_default();
    *times += 1;
    match *times {
        1 => {}
        2..=TIMES => name = format!("{name} {times}"),
        _ => return None,
    }
    let admin = if std::env::var_os(ADMIN).is_some() {
        "-parent"
    } else {
        ""
    };
    std::fs::create_dir_all(&folder).expect("the folder of the pictures");
    Some(folder.join(format!("{name}.{language}{admin}.webp")))
}

/// Adds to `wrong` what does not fit in `app`'s window, each line under
/// `what`, and says when the page has no title with a link back up above it,
/// or has it higher or lower than the other pages of the window
pub fn look<A: cosmic::Application>(
    wrong: &mut Vec<String>,
    app: &A,
    size: (f32, f32),
    what: &str,
) {
    static TITLES: Mutex<BTreeMap<String, f32>> = Mutex::new(BTreeMap::new());
    let find = look_at(wrong, app, size, what);
    if find.way_up != Some(true) {
        wrong.push(format!("{what}: no way back above the page's title"));
        return;
    }
    let window = format!("{} {size:?}", A::APP_ID);
    let mut titles = TITLES.lock().unwrap_or_else(|e| e.into_inner());
    let there = *titles.entry(window).or_insert(find.title_at);
    if (find.title_at - there).abs() >= 0.1 {
        wrong.push(format!(
            "{what}: the page's title is {:.0} px down, {there:.0} on another page",
            find.title_at
        ));
    }
}

/// The same for a page that has none above it: an app's first page, one that
/// the menu at the side opens, a page of the tour (Back is at its foot), a
/// small window or a dialog
pub fn look_first<A: cosmic::Application>(
    wrong: &mut Vec<String>,
    app: &A,
    size: (f32, f32),
    what: &str,
) {
    first(wrong, screen(app, size.0, size.1, what), what);
}

/// The same for a page laid out for the width that its test gave it: the
/// little room is another call
pub fn look_first_at_width<A: cosmic::Application>(
    wrong: &mut Vec<String>,
    app: &A,
    size: (f32, f32),
    what: &str,
) {
    first(wrong, as_it_is(app, size.0, size.1, what), what);
}

fn first(wrong: &mut Vec<String>, find: Find, what: &str) {
    if find.way_up == Some(true) {
        wrong.push(format!("{what}: a way back above a first page's title"));
    }
    wrong.extend(find.wrong.iter().map(|line| format!("{what}: {line}")));
}

fn look_at<A: cosmic::Application>(
    wrong: &mut Vec<String>,
    app: &A,
    (width, height): (f32, f32),
    what: &str,
) -> Find {
    let mut find = screen(app, width, height, what);
    let lines = std::mem::take(&mut find.wrong);
    wrong.extend(lines.into_iter().map(|line| format!("{what}: {line}")));
    find
}

/// Each page of the window's menu in turn, and what does not fit on it
pub fn menu_pages<A: cosmic::Application>(app: &mut A, width: f32, height: f32) -> Vec<String> {
    let pages: Vec<_> = app
        .nav_model()
        .map(|model| model.iter().collect())
        .unwrap_or_default();
    let mut found = Vec::new();
    for (index, page) in pages.into_iter().enumerate() {
        let _ = app.on_nav_select(page);
        let name = app
            .nav_model()
            .and_then(|model| model.text(page))
            .unwrap_or_default()
            .to_owned();
        // (the picture's name is the same in every language)
        let picture = format!("Menu, page {}", index + 1);
        found.extend(
            screen(app, width, height, &picture)
                .wrong
                .into_iter()
                .map(|line| format!("{name}: {line}")),
        );
    }
    found
}

/// Runs `check` in each language of the apps, for an administrator and for
/// another account, each time in a process of its own (both are chosen once
/// for a process), in an empty home folder: a new account. `test` is the test's full name, as cargo prints
/// it. `check` returns what is wrong, as lines.
pub fn each_language(test: &str, check: impl FnOnce() -> Vec<String>) {
    if let Some(code) = std::env::var_os(CHILD) {
        // (the longer hours of US English)
        sterenn_apps::hours::set_twelve(code == "en");
        sterenn_apps::system::show_as_admin(std::env::var_os(ADMIN).is_some());
        let wrong = check();
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
        return;
    }
    let me = std::env::current_exe().expect("the test program");
    let fonts = fonts_folder();
    let mut failed = Vec::new();
    let codes = std::iter::once("en").chain(sterenn_apps::i18n::LANGUAGES.iter().map(|l| l.code));
    // (every language at the same time)
    let mut runs = Vec::new();
    for (code, admin) in codes.flat_map(|code| [(code, true), (code, false)]) {
        let home = std::env::temp_dir().join(format!(
            "fits-{}-{code}-{admin}-{}",
            test.replace("::", "-"),
            std::process::id()
        ));
        std::fs::create_dir_all(&home).expect("a home folder");
        let mut run = Command::new(&me);
        if admin {
            run.env(ADMIN, "1");
        }
        run.args([test, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, code)
            .env(FONTS, &fonts)
            .env("LANGUAGE", code)
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        if let Some(clock) = std::env::var_os(CLOCK).filter(|_| [DARK, LIGHT].contains(&code)) {
            run.env("LD_PRELOAD", clock).env("TZ", "UTC");
        }
        let run = run
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the test program runs");
        runs.push((code, admin, home, run));
    }
    for (code, admin, home, run) in runs {
        let run = run.wait_with_output().expect("the test program's answer");
        let _ = std::fs::remove_dir_all(&home);
        if !run.status.success() {
            let said = String::from_utf8_lossy(&run.stderr);
            let lines: Vec<&str> = said
                .lines()
                .filter(|line| {
                    [
                        " scrolls by ",
                        " is cut ",
                        " lines (",
                        " is the key ",
                        " way back above ",
                        " px down, ",
                        " is split",
                        " is out of reach ",
                        " has a contrast ",
                        " touches a ",
                        "panicked",
                    ]
                    .iter()
                    .any(|sign| line.contains(sign))
                })
                .collect();
            let account = if admin { ", administrator" } else { "" };
            failed.push(format!("{code}{account}:\n{}", lines.join("\n")));
        }
    }
    assert!(
        failed.is_empty(),
        "At their default size:\n{}",
        failed.join("\n")
    );
}
