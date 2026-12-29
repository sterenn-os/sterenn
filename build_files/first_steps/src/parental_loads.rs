// Parental controls: the code that a program of the system takes from a
// child's files without being given a script. Variables tell every program
// which libraries to load and an interpreter where its modules are, and
// Python looks for some in the account's own folder. The session gets its
// variables from files of the child (~/.bashrc), so a program that takes a
// file of the child is stopped as one it downloaded (parental_policy.rs).

use super::Process;
use super::policy::base_name;
use std::io::Read;
use std::path::Path;

/// Variables of every program: libraries, by their path. One named without
/// a "/" comes from the system's folders
const FILES: &[&str] = &[
    "LD_PRELOAD",
    "LD_AUDIT",
    "GDK_PIXBUF_MODULE_FILE",
    "GTK_IM_MODULE_FILE",
    "GTK_MODULES",
    "VK_ADD_DRIVER_FILES",
    "VK_DRIVER_FILES",
    "VK_ICD_FILENAMES",
    "__EGL_VENDOR_LIBRARY_FILENAMES",
];
/// ... and folders with libraries, or with what names some
const FOLDERS: &[&str] = &[
    "ALSA_PLUGIN_DIR",
    "GBM_BACKENDS_PATH",
    "GCONV_PATH",
    "GI_TYPELIB_PATH",
    "GIO_EXTRA_MODULES",
    "GIO_MODULE_DIR",
    "GST_PLUGIN_PATH",
    "GST_PLUGIN_SYSTEM_PATH",
    "GTK_EXE_PREFIX",
    "GTK_PATH",
    "LIBGL_DRIVERS_PATH",
    "LIBVA_DRIVERS_PATH",
    "PIPEWIRE_MODULE_DIR",
    "QML_IMPORT_PATH",
    "QML2_IMPORT_PATH",
    "QT_PLUGIN_PATH",
    "QT_QPA_PLATFORM_PLUGIN_PATH",
    "SPA_PLUGIN_DIR",
    "VDPAU_DRIVER_PATH",
    "VK_ADD_IMPLICIT_LAYER_PATH",
    "VK_ADD_LAYER_PATH",
    "VK_IMPLICIT_LAYER_PATH",
    "VK_LAYER_PATH",
    "__EGL_VENDOR_LIBRARY_DIRS",
];

/// Those of an interpreter, by its name: folders of modules, then options
/// or code, which the system never sets
type Modules = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
);
const MODULES: &[Modules] = &[
    (
        "python",
        &["PYTHONPATH", "PYTHONHOME", "PYTHONPYCACHEPREFIX"],
        &["PYTHONPLATLIBDIR"],
    ),
    ("perl", &["PERL5LIB", "PERLLIB"], &["PERL5OPT", "PERL5DB"]),
    ("ruby", &["RUBYLIB"], &["RUBYOPT"]),
    ("node", &["NODE_PATH"], &["NODE_OPTIONS"]),
    (
        "java",
        &["CLASSPATH"],
        &["JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS"],
    ),
    ("lua", &[], &["LUA_PATH", "LUA_CPATH", "LUA_INIT"]),
    ("tclsh", &["TCLLIBPATH", "TCL_LIBRARY"], &[]),
    ("gawk", &["AWKPATH", "AWKLIBPATH"], &[]),
];

/// Whether a part of a variable's value counts for a process
type Counts = fn(&Process, &str) -> bool;

/// More than the variables of a session ever take
const MOST: u64 = 1024 * 1024;
/// ... and than a folder of libraries holds
const MOST_FILES: usize = 10_000;

/// The variables a process was started with. None when they are too many:
/// what counts may be hidden behind
pub fn environment(pid: u32) -> Option<Vec<(String, String)>> {
    let mut bytes = Vec::new();
    if let Ok(file) = std::fs::File::open(crate::host::file(&format!("/proc/{pid}/environ"))) {
        let _ = file.take(MOST).read_to_end(&mut bytes);
    }
    let variables = bytes.split(|byte| *byte == 0).filter_map(|variable| {
        let variable = String::from_utf8_lossy(variable);
        let (name, value) = variable.split_once('=')?;
        Some((name.to_owned(), value.to_owned()))
    });
    ((bytes.len() as u64) < MOST).then(|| variables.collect())
}

/// The files and folders that a process takes code from by itself. A folder
/// that is not there counts for nothing, as a program does without it.
pub(super) fn loads(process: &Process) -> Vec<String> {
    // (what cannot be told from a file of the child, for Process::place)
    let unknown = |name: &str| format!("/proc/{}/environ/{name}", process.pid);
    let Some(variables) = environment(process.pid) else {
        return vec![unknown("environ")];
    };
    let program = process.exe.as_deref();
    let name = program.and_then(base_name).unwrap_or_default();
    let letters = letters(&process.args);
    let (own, options) = MODULES
        .iter()
        .find(|(interpreter, ..)| *interpreter == name)
        .filter(|_| name != "python" || !letters.contains(['E', 'I']))
        .map_or((&[][..], &[][..]), |(_, folders, options)| {
            (folders, options)
        });
    let mut found = Vec::new();
    for (variable, value) in variables.iter().filter(|(_, value)| !value.is_empty()) {
        // (GST_PLUGIN_PATH_1_0, LUA_INIT_5_4)
        let variable = variable.trim_end_matches(|c: char| c == '_' || c.is_ascii_digit());
        let shared = FOLDERS.contains(&variable);
        // What separates its parts, and which of them count
        let (between, counts): (&[char], Counts) = match variable {
            "LD_LIBRARY_PATH" => (&[':', ';'], holds_libraries),
            _ if FILES.contains(&variable) => (&[':', ' '], |_, file| file.contains('/')),
            _ if shared || own.contains(&variable) => (&[':', ';'], is_there),
            _ if options.contains(&variable) => {
                found.push(unknown(variable));
                continue;
            }
            _ => continue,
        };
        // (the loader's own word for lib or lib64)
        let value = value.replace("${LIB}", "lib64").replace("$LIB", "lib64");
        for part in value.split(between) {
            if part.contains('$') && variable.starts_with("LD_") {
                found.push(unknown(variable));
                continue;
            }
            // An empty one is the current folder, but for the folders of
            // plugins
            let part = if part.is_empty() && !shared {
                "."
            } else {
                part
            };
            if !part.is_empty() && counts(process, part) {
                found.push(part.to_owned());
            }
        }
    }
    // Python also takes its modules from beside the name it is started
    // under, which can be a link of the child
    if name == "python"
        && let Some(started) = started_as(process, &variables)
    {
        found.push(started);
    }
    if name == "python" && !letters.contains(['s', 'I']) {
        let version = program.and_then(Path::file_name).unwrap_or_default();
        let version = version.to_string_lossy();
        let bases = variables.iter().filter_map(|(variable, value)| {
            Some(match variable.as_str() {
                "HOME" => format!("{value}/.local"),
                "PYTHONUSERBASE" => value.clone(),
                _ => return None,
            })
        });
        let folders = bases.map(|base| format!("{base}/lib/{version}/site-packages"));
        found.extend(folders.filter(|folder| is_there(process, folder)));
        // (Python finds the account's folder without it)
        if !variables.iter().any(|(variable, _)| variable == "HOME") {
            found.push(unknown("HOME"));
        }
    }
    found
}

/// The file whose name started a process: the first one in its folders of
/// programs, for a name alone
fn started_as(process: &Process, variables: &[(String, String)]) -> Option<String> {
    let name = process.args.first()?;
    if name.contains('/') {
        return is_there(process, name).then(|| name.clone());
    }
    let (_, folders) = variables.iter().find(|(variable, _)| variable == "PATH")?;
    // (an empty one is the current folder)
    let files = folders
        .split(':')
        .map(|folder| Path::new(folder).join(name));
    let mut files = files.map(|file| file.to_string_lossy().into_owned());
    files.find(|file| is_there(process, file))
}

/// The letters of the options before an interpreter's script
fn letters(args: &[String]) -> String {
    args.iter()
        .skip(1)
        .map_while(|word| word.strip_prefix('-'))
        .filter(|letters| !letters.starts_with('-'))
        // (what follows these is their value)
        .filter_map(|letters| letters.split(['W', 'X']).next())
        .collect()
}

/// Whether a folder is there for a process. True when that cannot be told:
/// a disk that the child mounted, which root cannot read
fn is_there(process: &Process, folder: &str) -> bool {
    let real = process.real(folder);
    real.is_some_and(|(_, real)| real.try_exists().unwrap_or(true))
}

fn holds_libraries(process: &Process, folder: &str) -> bool {
    let Some((_, real)) = process.real(folder) else {
        return false;
    };
    match std::fs::read_dir(real) {
        Ok(files) => files.flatten().enumerate().any(|(count, file)| {
            let name = file.file_name();
            let name = name.to_string_lossy();
            name.contains(".so") || name == "glibc-hwcaps" || count > MOST_FILES
        }),
        Err(error) => error.kind() == std::io::ErrorKind::PermissionDenied,
    }
}

#[cfg(test)]
#[path = "parental_loads_tests.rs"]
mod tests;
