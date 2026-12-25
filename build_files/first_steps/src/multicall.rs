// The six apps with a window are one program, /usr/libexec/sterenn-apps:
// they share most of their code (libcosmic, the look, the translations),
// which one program carries once. Each app keeps its own name, a link to
// the program in /usr/libexec (build_files/10-system-files.sh), and the
// name the program is started under says which app runs. Each app reads
// its command line itself, as a program of its own would.
//
// Under its own name, the program takes the app's name first:
// `sterenn-apps sterenn-tools --check` runs `sterenn-tools --check`.

use std::error::Error;
use std::ffi::OsStr;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum App {
    Tour,
    Tools,
    Parental,
    Sky,
    Capsule,
    Downloads,
}

/// The names the apps are started under: their links in /usr/libexec
const NAMES: &[(&str, App)] = &[
    ("sterenn-tour", App::Tour),
    ("sterenn-tools", App::Tools),
    // Control Center on its Updates page, its session watch, and its
    // notifications for the other programs: links to sterenn-tools
    // (build_files/20-cosmic.sh, build_files/50-services.sh)
    ("sterenn-updates", App::Tools),
    ("sterenn-session-watch", App::Tools),
    ("sterenn-notify", App::Tools),
    ("sterenn-parental-controls", App::Parental),
    ("sterenn-sky", App::Sky),
    ("sterenn-capsule", App::Capsule),
    ("sterenn-downloads", App::Downloads),
];

/// The app a program's path starts, by its file name
fn app_named(path: &OsStr) -> Option<App> {
    let name = Path::new(path).file_name()?;
    NAMES
        .iter()
        .find(|(known, _)| OsStr::new(known) == name)
        .map(|(_, app)| *app)
}

fn main() -> ExitCode {
    let mut args = std::env::args_os();
    let started_as = args.next().unwrap_or_default();
    if let Some(app) = app_named(&started_as) {
        return ended(run(app));
    }
    match args.next() {
        // Started again under the app's name, with the other arguments
        Some(name) if app_named(&name).is_some() => {
            let error = Command::new("/proc/self/exe").arg0(&name).args(args).exec();
            eprintln!("sterenn-apps: {error}");
            ExitCode::FAILURE
        }
        _ => {
            let names: Vec<&str> = NAMES.iter().map(|(name, _)| *name).collect();
            eprintln!(
                "Usage: sterenn-apps APP [OPTION...], APP being one of: {}",
                names.join(", ")
            );
            ExitCode::from(2)
        }
    }
}

fn run(app: App) -> Result<(), Box<dyn Error>> {
    sterenn_core::hours::follow_session();
    match app {
        App::Tour => sterenn_tour::main(),
        App::Tools => sterenn_tools::main(),
        App::Parental => sterenn_parental_controls::main(),
        App::Sky => sterenn_sky::main(),
        App::Capsule => sterenn_capsule::main(),
        App::Downloads => sterenn_downloads::main(),
    }
}

/// The program's end, as Rust ends a program whose main returned this
fn ended(result: Result<(), Box<dyn Error>>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {error:?}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(path: &str) -> Option<App> {
        app_named(OsStr::new(path))
    }

    #[test]
    fn each_link_starts_its_app() {
        for (path, app) in [
            ("/usr/libexec/sterenn-tour", App::Tour),
            ("/usr/libexec/sterenn-tools", App::Tools),
            ("/usr/libexec/sterenn-parental-controls", App::Parental),
            ("/usr/libexec/sterenn-sky", App::Sky),
            ("/usr/libexec/sterenn-capsule", App::Capsule),
            ("/usr/libexec/sterenn-downloads", App::Downloads),
            // Control Center under its other names, and a name without its
            // folder
            ("/usr/libexec/sterenn-updates", App::Tools),
            ("/usr/libexec/sterenn-session-watch", App::Tools),
            ("/usr/libexec/sterenn-notify", App::Tools),
            ("sterenn-tour", App::Tour),
        ] {
            assert_eq!(named(path), Some(app), "{path}");
        }
    }

    #[test]
    fn other_names_start_none() {
        for path in [
            // The program under its own name, or started through /proc
            "/usr/libexec/sterenn-apps",
            "/proc/self/exe",
            // The other programs of /usr/libexec, and names close to the apps'
            "/usr/libexec/sterenn-downloads-engine",
            "/usr/libexec/sterenn-tools-helper",
            "/usr/libexec/Sterenn-Tour",
            "/usr/libexec/",
            "",
        ] {
            assert_eq!(named(path), None, "{path}");
        }
    }

    #[test]
    fn every_app_has_a_name() {
        for app in [
            App::Tour,
            App::Tools,
            App::Parental,
            App::Sky,
            App::Capsule,
            App::Downloads,
        ] {
            assert!(NAMES.iter().any(|(_, named)| *named == app), "{app:?}");
        }
    }
}
