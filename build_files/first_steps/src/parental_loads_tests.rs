// What a process takes code from by itself: its variables, and Python's
// folder in the account.

use super::*;
use crate::host::Host;
use std::path::PathBuf;

/// A process of Léa's, in her home folder, with these variables
struct Lea {
    host: Host,
}

impl Lea {
    fn new(name: &str) -> Lea {
        let host = Host::new(name);
        for folder in ["/proc/42", "/home/lea", "/usr/lib/games"] {
            std::fs::create_dir_all(host.path(folder)).unwrap();
        }
        let link = |to: PathBuf, name: &str| {
            std::os::unix::fs::symlink(to, host.path(&format!("/proc/42/{name}"))).unwrap();
        };
        link(host.root.clone(), "root");
        link(host.path("/home/lea"), "cwd");
        Lea { host }
    }

    fn loads(&self, command: &str, variables: &[&str]) -> Vec<String> {
        let environ = format!("HOME=/home/lea\0{}\0", variables.join("\0"));
        self.loads_with(command, &environ)
    }

    fn loads_with(&self, command: &str, environ: &str) -> Vec<String> {
        self.host.write("/proc/42/environ", environ);
        let args: Vec<String> = command.split(' ').map(str::to_owned).collect();
        loads(&Process {
            pid: 42,
            exe: Some(Path::new("/usr/bin").join(&args[0])),
            args,
            ..Process::default()
        })
    }
}

#[test]
fn libraries_of_any_program() {
    let lea = Lea::new("loads-libraries");
    let files = |variables: &[&str]| lea.loads("cosmic-files", variables);
    assert!(files(&[]).is_empty());
    assert_eq!(
        files(&["LD_PRELOAD=libgamemode.so.0:/home/lea/a.so /usr/$LIB/b.so"]),
        ["/home/lea/a.so", "/usr/lib64/b.so"]
    );
    // What only the loader can tell is taken for the child's
    for (variable, value) in [
        ("LD_AUDIT", "$ORIGIN/../../home/lea/a.so"),
        ("LD_LIBRARY_PATH", "$ORIGIN/../../home/lea"),
    ] {
        let unknown = files(&[&format!("{variable}={value}")]);
        assert_eq!(unknown, [format!("/proc/42/environ/{variable}")]);
    }
    // Modules by their name are the system's
    assert!(files(&["GTK_MODULES=canberra-gtk-module:pk-gtk-module"]).is_empty());
    // A folder counts once libraries are in it. An empty one is the current
    // folder, as many scripts of the system leave it
    let folders = ["LD_LIBRARY_PATH=/usr/lib/games:/home/lea/lib:"];
    assert!(files(&folders).is_empty());
    lea.host.write("/home/lea/lib64/libc.so.6", "");
    lea.host.write("/home/lea/lib/libc.so.6", "");
    assert_eq!(files(&folders), ["/home/lea/lib"]);
    assert_eq!(
        files(&["LD_LIBRARY_PATH=/home/lea/$LIB"]),
        ["/home/lea/lib64"]
    );
    std::fs::create_dir(lea.host.path("/home/lea/glibc-hwcaps")).unwrap();
    assert_eq!(files(&folders), ["/home/lea/lib", "."]);
    // The other folders count when they are there
    let plugins = ["GST_PLUGIN_PATH_1_0=:/home/lea/lib:/home/lea/none"];
    assert_eq!(files(&plugins), ["/home/lea/lib"]);
    // A variable without a value says nothing
    assert!(files(&["LD_LIBRARY_PATH=", "LD_PRELOAD="]).is_empty());
    // More variables than a session has
    let long = format!("A={}", "x".repeat(1024 * 1024));
    let hidden = files(&[&long, "LD_PRELOAD=/home/lea/a.so"]);
    assert_eq!(hidden, ["/proc/42/environ/environ"]);
}

#[test]
fn modules_of_an_interpreter() {
    let lea = Lea::new("loads-modules");
    lea.host.write("/home/lea/lib/game.py", "");
    let modules = ["PYTHONPATH=/home/lea/lib", "PERL5OPT=-Mgame"];
    let script = "/usr/bin/firewall-config";
    let python = |options: &str| lea.loads(&format!("python3.15 {options}{script}"), &modules);
    assert_eq!(python(""), ["/home/lea/lib"]);
    assert_eq!(python("-sP "), ["/home/lea/lib"]);
    // (it then reads none of its variables)
    for options in ["-Es ", "-I "] {
        assert!(python(options).is_empty(), "{options}");
    }
    assert!(lea.loads("cosmic-files", &modules).is_empty());
    let options = lea.loads("perl5.44.0 /usr/bin/x", &modules);
    assert_eq!(options, ["/proc/42/environ/PERL5OPT"]);
    let init = lea.loads("lua5.4 /usr/bin/x", &["LUA_INIT_5_4=game()"]);
    assert_eq!(init, ["/proc/42/environ/LUA_INIT"]);
}

/// Python looks for modules in the account by itself, unless it is told not
/// to, as most scripts of the system do
#[test]
fn python_s_own_folder() {
    let lea = Lea::new("loads-python");
    let folder = "/home/lea/.local/lib/python3.15/site-packages";
    let python = |options: &str, variables: &[&str]| {
        lea.loads(&format!("python3.15 {options}/usr/bin/orca"), variables)
    };
    assert!(python("", &[]).is_empty());
    lea.host.write(&format!("{folder}/usercustomize.py"), "");
    assert_eq!(python("", &[]), [folder]);
    assert_eq!(python("-E ", &[]), [folder]);
    // (an "s" that is no option)
    assert_eq!(python("-Wignore::s ", &[]), [folder]);
    assert_eq!(python("--check-hash-based-pycs=always ", &[]), [folder]);
    for options in ["-s ", "-sP ", "-I "] {
        assert!(python(options, &[]).is_empty(), "{options}");
    }
    assert!(lea.loads("python3.14 /usr/bin/orca", &[]).is_empty());
    let other = lea.host.path("/home/lea/x/lib/python3.15/site-packages");
    std::fs::create_dir_all(other).unwrap();
    // (both are said: which one counts depends on its options)
    let folders = [folder, "/home/lea/x/lib/python3.15/site-packages"];
    assert_eq!(python("", &["PYTHONUSERBASE=/home/lea/x"]), folders);
    let nothing = lea.loads_with("python3.15 /usr/bin/orca", "");
    assert_eq!(nothing, ["/proc/42/environ/HOME"]);
}

/// Python takes its modules from beside the name it is started under
#[test]
fn python_by_a_link_of_the_child() {
    let lea = Lea::new("loads-link");
    lea.host.write("/usr/bin/python3.15", "");
    lea.host.write("/home/lea/bin/python3.15", "");
    let python = |name: &str, variables: &[&str]| {
        lea.host.write(
            "/proc/42/environ",
            &format!("HOME=/home/lea\0{}\0", variables.join("\0")),
        );
        loads(&Process {
            pid: 42,
            exe: Some("/usr/bin/python3.15".into()),
            args: vec![name.to_owned(), "-I".to_owned(), "/usr/bin/x".to_owned()],
            ..Process::default()
        })
    };
    let link = "/home/lea/bin/python3.15";
    assert_eq!(python(link, &[]), [link]);
    assert_eq!(python("bin/python3.15", &[]), ["bin/python3.15"]);
    assert!(python("/home/lea/none", &[]).is_empty());
    let first = ["PATH=/home/lea/none:/home/lea/bin:/usr/bin"];
    assert_eq!(python("python3.15", &first), [link]);
    let last = ["PATH=/usr/bin:/home/lea/bin"];
    assert_eq!(python("python3.15", &last), ["/usr/bin/python3.15"]);
    assert!(python("python3.15", &[]).is_empty());
}
