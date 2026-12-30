// What the windows of Sterenn OS's apps share (crate sterenn_apps): the tours
// (main.rs), Control Center (tools.rs), Parental controls (parental.rs),
// Tonight's sky (sky.rs), Capsule of the day (capsule.rs) and Downloads
// (downloads.rs). Compiled once into the apps' program (multicall.rs), each
// app using its part: the error card, the look, what is read from and
// written to the system, the lists of apps and developer tools.
//
// What needs no window comes from sterenn_core (core.rs) and is handed on
// here, so that a module is reached the same way from everywhere:
// crate::i18n in this crate, and in a program that imports it at its root.

pub use sterenn_core::{
    accounts, accounts_seen, calendar, days, downloads_browser_list, downloads_list,
    downloads_place, downloads_torrent_list, family_board, host, hours, i18n, login_sessions,
    missions_progress, network, notice, os_release, parental_apps, parental_browsers,
    parental_code, parental_days, parental_files, parental_links, parental_news, parental_requests,
    parental_rules, parental_sites, process, state_files, units, versions,
};

pub mod after_close;
pub mod apps;
pub mod backup_status;
mod columns;
pub mod devtools;
pub mod display_size;
pub mod double_click;
pub mod edition;
pub mod failure;
pub mod flatpaks;
pub mod front;
pub mod hardware;
pub mod layout;
pub mod live;
pub mod menu_keys;
mod one_of;
pub mod own_apps;
pub mod page_keys;
mod picture_preview;
pub mod space_key;
pub mod style;
mod switch_release;
pub mod system;
pub mod tip;
pub mod toasts;
pub mod toggle;
pub mod web_apps;
mod whole_pixels;

/// The apps' folder in the repository (build_files/first_steps), for the
/// tests that read its files and those of the rest of the repository
pub const WORKSPACE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/..");

/// Ends the app once its window is closed, without libcosmic's own exit:
/// its Wayland thread can destroy a window's rounded corners after the
/// display connection is gone, a crash in libwayland as the app closes.
/// What a button started and that still runs is waited for (after_close.rs)
pub fn quit() -> ! {
    after_close::leaves();
    host::quit()
}

/// Another window of this app, started by `program` (this program's own
/// file): under the name this one was started with, which tells the apps'
/// program which app to run (multicall.rs)
pub fn this_app(mut program: std::process::Command) -> std::process::Command {
    use std::os::unix::process::CommandExt;
    if let Some(name) = std::env::args_os().next() {
        program.arg0(name);
    }
    program
}

/// Opens a page of the guide in the session language ("docs/apps/#capsule",
/// the guide's home without one), from the website or from the computer when
/// there is no internet
pub const GUIDE: &str = "/usr/bin/sterenn-docs";

/// A page of the guide, from a window's "?" (style::help_button)
pub fn open_guide(page: &str) {
    process::spawn(GUIDE, &[page]);
}

/// The closed window is the app's own: it ends there (on_close_requested)
pub fn quit_if_main(core: &cosmic::app::Core, id: cosmic::iced::window::Id) {
    if core.main_window_id() == Some(id) {
        quit();
    }
}
