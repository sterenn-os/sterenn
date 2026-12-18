#![allow(dead_code)] // each window's tests use the part they need
//! For the tests of each window: lays out the whole window (header bar,
//! menu, page and dialog) with no screen and lists what scrolls there.
//! Our rule: at the window's default size, no page scrolls
//! (docs/interface.md). Texts take their real width: the fonts are
//! libcosmic's own copy of Open Sans, the one the apps carry.

use cosmic::ApplicationExt;
use cosmic::iced::advanced::renderer::Headless;
use cosmic::iced::advanced::widget::operation::Scrollable;
use cosmic::iced::advanced::widget::{Id, Operation};
use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
use cosmic::iced::{Pixels, Rectangle, Size, Vector};
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

/// Set in the processes `each_language` starts: the language, and the
/// folder of the fonts
const CHILD: &str = "STERENN_FITS_LANGUAGE";
const FONTS: &str = "STERENN_FITS_FONTS";

/// libcosmic's folder of Open Sans, from cargo's list of the packages built
/// for this computer
fn fonts_folder() -> PathBuf {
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
fn load_fonts() {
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

struct Find(Vec<String>);

impl Operation for Find {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        _translation: Vector,
        _state: &mut dyn Scrollable,
    ) {
        let over = content_bounds.height - bounds.height;
        if over >= 1.0 {
            // The page scrolls (style::page_frame and the menu pages), or a
            // part of it
            let page = id.is_some_and(|id| *id == Id::new(sterenn_apps::page_keys::PAGE));
            let what = if page { "the page" } else { "a part" };
            self.0.push(format!("{what} scrolls by {over:.0} px"));
        }
    }
}

/// What scrolls in `app`'s window at `width` × `height`: one line for each
/// part whose content is taller than its room
pub fn scrolls<A: cosmic::Application>(app: &A, width: f32, height: f32) -> Vec<String> {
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
    let mut ui = UserInterface::build(
        app.view_main(),
        Size::new(width, height),
        Cache::default(),
        &mut renderer,
    );
    let mut find = Find(Vec::new());
    ui.operate(&renderer, &mut find);
    find.0
}

/// Adds to `wrong` what scrolls in `app`'s window, each line under `what`
pub fn look<A: cosmic::Application>(
    wrong: &mut Vec<String>,
    app: &A,
    (width, height): (f32, f32),
    what: &str,
) {
    wrong.extend(
        scrolls(app, width, height)
            .into_iter()
            .map(|line| format!("{what}: {line}")),
    );
}

/// Each page of the window's menu in turn, and what scrolls on it
pub fn menu_pages<A: cosmic::Application>(app: &mut A, width: f32, height: f32) -> Vec<String> {
    let pages: Vec<_> = app
        .nav_model()
        .map(|model| model.iter().collect())
        .unwrap_or_default();
    let mut found = Vec::new();
    for page in pages {
        let _ = app.on_nav_select(page);
        let name = app
            .nav_model()
            .and_then(|model| model.text(page))
            .unwrap_or_default()
            .to_owned();
        found.extend(
            scrolls(app, width, height)
                .into_iter()
                .map(|line| format!("{name}: {line}")),
        );
    }
    found
}

/// Runs `check` once in each language of the apps, each in a process of
/// its own (the language is chosen once for a process), in an empty home
/// folder: a new account. `test` is the test's full name, as cargo prints
/// it. `check` returns what is wrong, as lines.
pub fn each_language(test: &str, check: impl FnOnce() -> Vec<String>) {
    if std::env::var_os(CHILD).is_some() {
        let wrong = check();
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
        return;
    }
    let me = std::env::current_exe().expect("the test program");
    let fonts = fonts_folder();
    let mut failed = Vec::new();
    let codes = std::iter::once("en").chain(sterenn_apps::i18n::LANGUAGES.iter().map(|l| l.code));
    for code in codes {
        let home = std::env::temp_dir().join(format!(
            "fits-{}-{code}-{}",
            test.replace("::", "-"),
            std::process::id()
        ));
        std::fs::create_dir_all(&home).expect("a home folder");
        let run = Command::new(&me)
            .args([test, "--exact", "--nocapture", "--test-threads=1"])
            .env(CHILD, code)
            .env(FONTS, &fonts)
            .env("LANGUAGE", code)
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", &home)
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("XDG_DATA_HOME", home.join(".local/share"))
            .env("XDG_STATE_HOME", home.join(".local/state"))
            .env("XDG_CACHE_HOME", home.join(".cache"))
            .env_remove("DBUS_SESSION_BUS_ADDRESS")
            .output()
            .expect("the test program runs");
        let _ = std::fs::remove_dir_all(&home);
        if !run.status.success() {
            let said = String::from_utf8_lossy(&run.stderr);
            let lines: Vec<&str> = said
                .lines()
                .filter(|line| line.contains(" scrolls by ") || line.contains("panicked"))
                .collect();
            failed.push(format!("{code}:\n{}", lines.join("\n")));
        }
    }
    assert!(
        failed.is_empty(),
        "At their default size:\n{}",
        failed.join("\n")
    );
}
