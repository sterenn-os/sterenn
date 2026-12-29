// What a child's program may run: the applications, the programs a child
// brought, the interpreters' scripts, and the processes read from /proc.

use super::super::tests::app;
use super::*;

#[test]
fn flatpak_scope() {
    assert_eq!(
        flatpak_of(
            "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-com.discordapp.Discord-12345.scope\n"
        ),
        Some("com.discordapp.Discord".to_owned())
    );
    assert_eq!(
        flatpak_of(
            "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-org.foo\\x2dbar.App-7.scope"
        ),
        Some("org.foo-bar.App".to_owned())
    );
    assert_eq!(
        flatpak_of("0::/user.slice/user-1001.slice/session-3.scope"),
        None
    );
    // (one line a hierarchy, the session's first)
    assert_eq!(
        flatpak_of(
            "1:name=systemd:/user.slice/session-3.scope\n0::/app.slice/app-flatpak-org.a.Game-9.scope\n"
        ),
        Some("org.a.Game".to_owned())
    );
}

fn process(exe: Option<&str>, owner: u32, cgroup: &str, args: &[&str]) -> Process {
    Process {
        pid: 1,
        exe: exe.map(PathBuf::from),
        exe_owner: exe.map(|_| owner),
        cgroup: cgroup.to_owned(),
        args: args.iter().map(|a| a.to_string()).collect(),
        ..Default::default()
    }
}

/// Files as the tests see them: the child's under /var/home, the
/// system's under /usr, nothing else
fn place(file: &str) -> Place {
    if file.starts_with("/var/home/") || !file.starts_with('/') {
        Place::Theirs
    } else if file.starts_with("/dev/") {
        Place::Input
    } else if file.starts_with("/usr/") {
        Place::System
    } else {
        Place::Missing
    }
}

#[test]
fn stops_kde_connect_only_without_a_phone() {
    let apps = [app("files", None, Some("/usr/bin/cosmic-files"))];
    let allowed: BTreeSet<String> = ["files".to_owned()].into();
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let daemon = process(Some("/usr/bin/kdeconnectd"), 0, session, &["kdeconnectd"]);
    let files = process(Some("/usr/bin/cosmic-files"), 0, session, &["cosmic-files"]);
    assert_eq!(Policy::new(&apps, &allowed).check(&daemon, &place), None);
    let policy = Policy::new(&apps, &allowed).without_phone();
    assert_eq!(
        policy.check(&daemon, &place),
        Some(Stop::App("KDE Connect".to_owned()))
    );
    assert_eq!(policy.check(&files, &place), None);
}

/// Applications not validated: only the apps of the child's own Flatpak
/// installation wait for a parent (a downloaded program runs)
#[test]
fn own_installation_waits_for_a_parent() {
    let apps = [app("discord", Some("com.discordapp.Discord"), None)];
    let scope = |id: &str| {
        format!(
            "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-{id}-42.scope\n"
        )
    };
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let system = BTreeSet::from(["com.discordapp.Discord".to_owned()]);
    let policy = Policy::own_only(&system, &BTreeSet::new());
    let check = |exe: &str, owner: u32, cgroup: &str| {
        policy.check(&process(Some(exe), owner, cgroup, &[]), &place)
    };
    assert_eq!(
        check("/app/bin/discord", 0, &scope("com.discordapp.Discord")),
        None
    );
    assert_eq!(check("/usr/bin/cosmic-term", 0, session), None);
    assert_eq!(check("/var/home/lea/Downloads/run", 1001, session), None);
    let game = process(Some("/app/bin/game"), 0, &scope("com.example.Game"), &[]);
    assert_eq!(
        policy.check(&game, &place),
        Some(Stop::App("Game".to_owned()))
    );
    // What the child asks a parent for: the Flatpak's main launcher
    assert_eq!(policy.launcher(&game), Some("com.example.Game".to_owned()));
    // Allowed by a parent (a request answered, or ticked)
    let allowed = BTreeSet::from(["com.example.Game".to_owned()]);
    for policy in [
        Policy::own_only(&system, &allowed),
        Policy::new(&apps, &allowed),
    ] {
        assert_eq!(policy.check(&game, &place), None);
    }
}

#[test]
fn policy() {
    let apps = [
        app("firefox", Some("org.mozilla.firefox"), None),
        app("discord", Some("com.discordapp.Discord"), None),
        app("term", None, Some("/usr/bin/cosmic-term")),
        app("files", None, Some("/usr/bin/cosmic-files")),
        app("shell", None, Some("/usr/bin/bash")),
    ];
    let allowed: BTreeSet<String> = ["firefox", "files"].iter().map(|s| s.to_string()).collect();
    let policy = Policy::new(&apps, &allowed);
    let scope = |id: &str| {
        format!(
            "0::/user.slice/user-1001.slice/user@1001.service/app.slice/app-flatpak-{id}-42.scope\n"
        )
    };
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let check = |exe: Option<&str>, owner: u32, cgroup: &str, args: &[&str]| {
        policy.check(&process(exe, owner, cgroup, args), &place)
    };
    assert_eq!(
        check(
            Some("/app/lib/firefox/firefox"),
            0,
            &scope("org.mozilla.firefox"),
            &[]
        ),
        None
    );
    assert_eq!(
        check(
            Some("/app/discord/Discord"),
            0,
            &scope("com.discordapp.Discord"),
            &[]
        ),
        Some(Stop::App("DISCORD".to_owned()))
    );
    // What the child can ask a parent for: the launcher
    let discord = process(
        Some("/app/discord/Discord"),
        0,
        &scope("com.discordapp.Discord"),
        &[],
    );
    assert_eq!(policy.launcher(&discord).as_deref(), Some("discord"));
    let term = process(Some("/usr/bin/cosmic-term"), 0, session, &[]);
    assert_eq!(policy.launcher(&term).as_deref(), Some("term"));
    // Not in the list (installed later, or for the child alone): its id
    // as its launcher, the id's last word as its name
    let tor = process(None, 0, &scope("org.torproject.torbrowser-launcher"), &[]);
    assert_eq!(
        policy.launcher(&tor).as_deref(),
        Some("org.torproject.torbrowser-launcher")
    );
    assert_eq!(
        check(None, 0, &scope("org.torproject.torbrowser-launcher"), &[]),
        Some(Stop::App("Torbrowser-launcher".to_owned()))
    );
    // In a control group named as an allowed Flatpak's, but outside any
    // sandbox, or a program of the system: checked as any other
    let outside = |exe: &str, host_root: bool, host_program: bool| {
        let process = Process {
            host_root,
            host_program,
            ..process(Some(exe), 0, &scope("org.mozilla.firefox"), &[])
        };
        policy.check(&process, &place)
    };
    let term = Some(Stop::App("TERM".to_owned()));
    assert_eq!(outside("/usr/bin/cosmic-term", true, true), term);
    assert_eq!(outside("/usr/bin/cosmic-term", false, true), term);
    assert_eq!(outside("/usr/bin/cosmic-term", true, false), term);
    assert_eq!(outside("/usr/bin/cosmic-files", true, true), None);
    // Flatpak's own helpers there (bwrap) are the system's, and run
    assert_eq!(outside("/usr/bin/bwrap", false, true), None);
    // A game of an allowed Flatpak, in the child's files, and a script
    // inside an allowed Flatpak
    assert_eq!(
        check(
            Some("/var/home/lea/.var/app/org.mozilla.firefox/x"),
            1001,
            &scope("org.mozilla.firefox"),
            &[]
        ),
        None
    );
    assert_eq!(
        check(
            Some("/usr/bin/python3"),
            0,
            &scope("org.mozilla.firefox"),
            &["python3", "-c", "1"]
        ),
        None
    );
    assert_eq!(
        check(Some("/usr/bin/cosmic-term"), 0, session, &[]),
        Some(Stop::App("TERM".to_owned()))
    );
    assert_eq!(check(Some("/usr/bin/cosmic-files"), 0, session, &[]), None);
    assert_eq!(check(Some("/usr/bin/bash"), 0, session, &["bash"]), None);
    assert_eq!(
        check(
            Some("/var/home/lea/Downloads/tor-browser/Browser/firefox"),
            1001,
            session,
            &[]
        ),
        Some(Stop::Downloaded("firefox".to_owned()))
    );
    assert_eq!(check(None, 0, session, &[]), None);
    // A program of a container: a path of the system, a file of the child
    assert_eq!(
        check(Some("/usr/bin/torbrowser"), 1001, session, &["torbrowser"]),
        Some(Stop::Downloaded("torbrowser".to_owned()))
    );
    assert_eq!(
        check(Some("/usr/bin/bash"), 524288, session, &["bash"]),
        Some(Stop::Downloaded("bash".to_owned()))
    );
}

#[test]
fn scripts() {
    let policy = Policy::default();
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let check =
        |exe: &str, args: &[&str]| policy.check(&process(Some(exe), 0, session, args), &place);
    let downloaded = |name: &str| Some(Stop::Downloaded(name.to_owned()));
    let code = |name: &str| Some(Stop::Code(name.to_owned()));
    // Scripts of the child: as an argument, or started at once (the
    // kernel gives the script to its interpreter)
    assert_eq!(
        check(
            "/usr/bin/python3.14",
            &["python3", "/var/home/lea/Downloads/jeu.py"]
        ),
        downloaded("jeu.py")
    );
    assert_eq!(
        check("/usr/bin/bash", &["/bin/bash", "./jeu.sh"]),
        downloaded("jeu.sh")
    );
    // A script that is nowhere: the shell says so itself
    assert_eq!(check("/usr/bin/bash", &["bash", "/opt/nothing.sh"]), None);
    assert_eq!(
        check(
            "/usr/bin/bash",
            &["bash", "-e", "-o", "pipefail", "/var/home/lea/x.sh"]
        ),
        downloaded("x.sh")
    );
    assert_eq!(
        check("/usr/bin/perl", &["perl", "-w", "/var/home/lea/x.pl"]),
        downloaded("x.pl")
    );
    assert_eq!(
        check(
            "/usr/bin/node",
            &["node", "--require", "/usr/lib/x.js", "/var/home/lea/x.js"]
        ),
        downloaded("x.js")
    );
    assert_eq!(
        check(
            "/usr/bin/java",
            &["java", "-jar", "/var/home/lea/Minecraft.jar"]
        ),
        downloaded("Minecraft.jar")
    );
    // Scripts of the system run, whatever their options (Fedora's
    // shebangs: -sP, -Es)
    assert_eq!(
        check(
            "/usr/bin/python3",
            &[
                "/usr/bin/python3",
                "-sP",
                "/usr/bin/input-remapper-control",
                "--command",
                "autoload"
            ]
        ),
        None
    );
    assert_eq!(
        check(
            "/usr/bin/python3",
            &["/usr/bin/python3", "-Es", "/usr/bin/firewall-config"]
        ),
        None
    );
    assert_eq!(
        check("/usr/bin/python3", &["python3", "-I", "/usr/lib/x.py"]),
        None
    );
    assert_eq!(
        check(
            "/usr/bin/sh",
            &["sh", "/usr/bin/xdg-open", "https://example.com"]
        ),
        None
    );
    // A shell's own commands, and an interactive shell
    assert_eq!(
        check(
            "/usr/bin/bash",
            &["bash", "-c", "python3 /var/home/lea/x.py"]
        ),
        None
    );
    assert_eq!(check("/usr/bin/bash", &["bash", "-ec", "true"]), None);
    assert_eq!(check("/usr/bin/bash", &["-bash"]), None);
    assert_eq!(
        check("/usr/bin/bash", &["bash", "-s", "/var/home/lea/x"]),
        None
    );
    // Code that is not a script of the system
    assert_eq!(check("/usr/bin/python3", &["python3"]), code("python3"));
    assert_eq!(
        check("/usr/bin/python3", &["python3", "-c", "import os"]),
        code("python3")
    );
    assert_eq!(
        check("/usr/bin/python3", &["python3", "-Sc", "import os"]),
        code("python3")
    );
    assert_eq!(
        check("/usr/bin/python3", &["python3", "-m", "game"]),
        code("python3")
    );
    assert_eq!(
        check("/usr/bin/python3", &["python3", "-"]),
        code("python3")
    );
    assert_eq!(
        check("/usr/bin/perl", &["perl", "-e", "print 1"]),
        code("perl")
    );
    assert_eq!(check("/usr/bin/node", &["node", "-e", "1"]), code("node"));
    // A script of the system, with a module of the child
    for option in ["-I.", "-Mgame", "-mgame", "-d:game"] {
        let args = ["perl", option, "/usr/bin/x"];
        assert_eq!(check("/usr/bin/perl", &args), code("perl"), "{option}");
    }
    for module in [
        "-I/var/home/lea/lib",
        "-I./lib",
        "-I=/usr/lib:/var/home/lea/lib",
    ] {
        let args = ["gjs", module, "/usr/share/x.js"];
        assert_eq!(check("/usr/bin/gjs", &args), downloaded("lib"));
    }
    assert_eq!(
        check("/usr/bin/gjs", &["gjs", "-I/usr/lib", "/usr/share/x.js"]),
        None
    );
    // Java: its folders of classes, not a property that names no code
    let java = |option: &[&str]| {
        let args = [&["java"], option, &["-jar", "/usr/share/x.jar"]].concat();
        check("/usr/bin/java", &args)
    };
    assert_eq!(
        java(&["-Djava.library.path=/var/home/lea/lib"]),
        downloaded("lib")
    );
    assert_eq!(java(&["-Djava.io.tmpdir=/var/home/lea/tmp"]), None);
    assert_eq!(java(&["-cp", "/usr/share/java"]), None);
    // (a class of its own, here, a name is a file of the child)
    assert!(check("/usr/bin/java", &["java", "-cp", "/var/home/lea", "Game"]).is_some());
    assert_eq!(
        check("/usr/bin/python3", &["python3", "/nonexistent/x.py"]),
        code("python3")
    );
    // What it is given to read, however it is named
    assert_eq!(
        check("/usr/bin/python3", &["python3", "/dev/stdin"]),
        code("python3")
    );
    assert_eq!(check("/usr/bin/bash", &["bash", "/dev/stdin"]), None);
    // Not an interpreter
    assert_eq!(
        check(
            "/usr/bin/cosmic-files",
            &["cosmic-files", "/var/home/lea/x.py"]
        ),
        None
    );
}

/// A program of the system that takes code from the child's files, an editor
/// that runs any code and what the loader starts: only for a child who may
/// use a terminal, or that very program
#[test]
fn code_brought_into_a_program_of_the_system() {
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let mut apps = [
        app("term", None, Some("/usr/bin/cosmic-term")),
        app("files", None, Some("/usr/bin/cosmic-files")),
        app("vim", None, Some("/usr/bin/vim")),
    ];
    apps[0].categories = vec!["TerminalEmulator".to_owned()];
    let policy = |allowed: &[&str]| {
        let allowed = allowed.iter().map(|id| (*id).to_owned()).collect();
        Policy::new(&apps, &allowed)
    };
    let loading = |loads: &[&str]| Process {
        loads: loads.iter().map(|file| (*file).to_owned()).collect(),
        ..process(Some("/usr/bin/cosmic-files"), 0, session, &["cosmic-files"])
    };
    let theirs = loading(&["/usr/lib64/x.so", "/var/home/lea/game.so"]);
    let stop = Some(Stop::Downloaded("game.so".to_owned()));
    assert_eq!(policy(&["files"]).check(&theirs, &place), stop);
    assert_eq!(policy(&["files", "term"]).check(&theirs, &place), None);
    let system = loading(&["/usr/lib64/x.so", "/nowhere"]);
    assert_eq!(policy(&["files"]).check(&system, &place), None);
    // Applications not validated: a downloaded program runs, this too
    let own = Policy::own_only(&BTreeSet::new(), &BTreeSet::new());
    assert_eq!(own.check(&theirs, &place), None);

    let run = |allowed: &[&str], program: &str, args: &[&str]| {
        policy(allowed).check(&process(Some(program), 0, session, args), &place)
    };
    let make = Some(Stop::Code("make".to_owned()));
    assert_eq!(run(&["files"], "/usr/bin/make", &["make"]), make);
    assert_eq!(run(&["term"], "/usr/bin/make", &["make"]), None);
    assert_eq!(run(&["vim"], "/usr/bin/vim", &["vim"]), None);
    let vim = Some(Stop::App("VIM".to_owned()));
    assert_eq!(run(&["term"], "/usr/bin/vim", &["vim"]), vim);
    // What starts any program under its own name, and the system's scripts
    // that run any other
    let loader = "ld-linux-x86-64.so.2";
    for (program, args, name) in [
        (loader, &[loader, "/bin/cosmic-term"][..], loader),
        ("qemu-aarch64-static", &["game"], "qemu-aarch64-static"),
        ("python3.15", &["python3", "/usr/bin/pip-3.15"], "pip-3.15"),
        ("python3.15", &["python3", "/usr/bin/pydoc3"], "pydoc3"),
    ] {
        let program = format!("/usr/bin/{program}");
        let stop = Some(Stop::Code(name.to_owned()));
        assert_eq!(run(&["files"], &program, args), stop, "{program}");
        assert_eq!(run(&["term"], &program, args), None, "{program}");
    }
    // What cannot be told has the program's name
    let unknown = loading(&["/proc/42/environ/LD_AUDIT"]);
    let of_proc = |file: &str| match file {
        "/proc/42/environ/LD_AUDIT" => Place::Theirs,
        file => place(file),
    };
    let stop = Some(Stop::Downloaded("cosmic-files".to_owned()));
    assert_eq!(policy(&["files"]).check(&unknown, &of_proc), stop);
    let here = loading(&["."]);
    assert_eq!(policy(&["files"]).check(&here, &place), stop);
    let gjs = ["gjs", "-I", "/var/home/lea/..", "/usr/share/x.js"];
    let stop = Some(Stop::Downloaded("gjs".to_owned()));
    assert_eq!(run(&["files"], "/usr/bin/gjs", &gjs), stop);

    // Time up with the applications for school kept: what the desktop loads
    // is judged as it was the rest of the day
    let school = |usual: &Policy| policy(&["files"]).for_school(usual).check(&theirs, &place);
    let stop = Some(Stop::Downloaded("game.so".to_owned()));
    assert_eq!(school(&policy(&["files"])), stop);
    assert_eq!(school(&policy(&["term"])), None);
    assert_eq!(school(&own), None);
    // ... not what the child starts
    for program in ["/usr/bin/make", "/usr/lib64/ld-linux-x86-64.so.2"] {
        let started = process(Some(program), 0, session, &["x", "/var/home/lea/game"]);
        let name = program.rsplit('/').next().unwrap().to_owned();
        for usual in [&own, &policy(&["term"])] {
            let stop = policy(&["files"]).for_school(usual).check(&started, &place);
            assert_eq!(stop, Some(Stop::Code(name.clone())));
        }
    }
}

#[test]
fn interpreters() {
    let kind = |p: &str| interpreter(Path::new(p));
    assert_eq!(kind("/usr/bin/python3.14"), Some(Interpreter::Code));
    assert_eq!(kind("/usr/bin/perl5.40.2"), Some(Interpreter::Code));
    assert_eq!(kind("/usr/bin/lua5.4"), Some(Interpreter::Code));
    assert_eq!(
        kind("/usr/lib/jvm/java-21/bin/java"),
        Some(Interpreter::Code)
    );
    assert_eq!(kind("/usr/bin/bash"), Some(Interpreter::Shell));
    assert_eq!(kind("/usr/bin/sh"), Some(Interpreter::Shell));
    // (the loader by any of its names, a library is none)
    for program in [
        "/usr/lib64/ld-linux-x86-64.so.2",
        "/usr/lib/ld-linux-aarch64.so.1",
        "/usr/lib/ld-linux",
        "/usr/lib64/ld-2.39.so",
        "/usr/lib/ld.so",
        "/usr/bin/vim",
        "/usr/bin/vi",
        "/usr/bin/emacs-30.2-pgtk",
        "/usr/bin/qemu-aarch64_be-static",
    ] {
        assert_eq!(kind(program), Some(Interpreter::Workshop), "{program}");
    }
    assert_eq!(kind("/usr/bin/qemu-ga"), None);
    assert_eq!(kind("/usr/lib64/libgame.so"), None);
    assert_eq!(kind("/usr/bin/ld-tool"), None);
    assert_eq!(kind("/usr/bin/cosmic-term"), None);
    assert_eq!(kind("/usr/bin/pythonista"), None);
    assert_eq!(kind("/usr/bin/shotwell"), None);
}

#[test]
fn downloaded() {
    assert!(is_downloaded(Path::new(
        "/var/home/lea/Downloads/tor-browser/firefox"
    )));
    assert!(is_downloaded(Path::new("/tmp/.mount_torbrXYZ/AppRun")));
    // (the folder itself, where libraries are looked for)
    for folder in ["/tmp", "/var/tmp", "/home"] {
        assert!(is_downloaded(Path::new(folder)), "{folder}");
    }
    assert!(!is_downloaded(Path::new("/tmpfiles/x")));
    assert!(!is_downloaded(Path::new("/usr/bin/cosmic-term")));
    assert!(!is_downloaded(Path::new("/app/bin/discord")));
}

/// Where each interpreter's script is on its command line: its options
/// with a value, its code given inline, and its options naming a file
#[test]
fn each_interpreter_s_options() {
    let found = |program: &str, args: &[&str]| -> String {
        let args: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        match script(Path::new(program), &args) {
            Script::File(file) => file.to_owned(),
            Script::Inline => "inline".to_owned(),
            Script::Input => "input".to_owned(),
        }
    };
    let cases: &[(&str, &[&str], &str)] = &[
        (
            "/usr/bin/ruby",
            &["ruby", "-I", "lib", "-r", "json", "x.rb"],
            "x.rb",
        ),
        ("/usr/bin/ruby", &["ruby", "-we", "puts 1"], "inline"),
        (
            "/usr/bin/python3",
            &["python3", "-X", "dev", "x.py"],
            "x.py",
        ),
        ("/usr/bin/python3", &["python3", "--", "-x.py"], "-x.py"),
        // (a value in the same word, or after the last letter of one)
        ("/usr/bin/python3", &["python3", "-Wignore", "x.py"], "x.py"),
        (
            "/usr/bin/python3",
            &["python3", "-sW", "once", "x.py"],
            "x.py",
        ),
        ("/usr/bin/python3", &["python3", "-si", "x.py"], "inline"),
        ("/usr/bin/bash", &["bash", "-euo", "pipefail", "x"], "x"),
        ("/usr/bin/java", &["java", "-Xshare:dump", "x.jar"], "x.jar"),
        // (what follows an option for a file is one, whatever its name)
        ("/usr/bin/php", &["php", "-f", "-x.php"], "-x.php"),
        ("/usr/bin/java", &["java", "-jar", "-x.jar"], "-x.jar"),
        ("/usr/bin/gjs", &["gjs", "-m", "-x.js"], "-x.js"),
        ("/usr/bin/guile", &["guile", "-s", "-x.scm"], "-x.scm"),
        (
            "/usr/bin/lua5.4",
            &["lua", "-l", "socket", "x.lua"],
            "x.lua",
        ),
        ("/usr/bin/luajit", &["luajit", "-e", "print(1)"], "inline"),
        (
            "/usr/bin/php",
            &["php", "-d", "x=1", "-c", "php.ini", "x.php"],
            "x.php",
        ),
        ("/usr/bin/php", &["php", "-r", "echo 1;"], "inline"),
        ("/usr/bin/php", &["php", "-f", "x.php"], "x.php"),
        ("/usr/bin/java", &["java", "-cp", "lib", "Main"], "Main"),
        (
            "/usr/bin/java",
            &["java", "--module", "game/Main"],
            "inline",
        ),
        ("/usr/bin/gjs", &["gjs", "-I", "lib", "x.js"], "x.js"),
        ("/usr/bin/gjs", &["gjs", "-c", "print(1)"], "inline"),
        ("/usr/bin/gjs", &["gjs", "-m", "x.js"], "x.js"),
        ("/usr/bin/guile", &["guile", "-L", "lib", "x.scm"], "x.scm"),
        ("/usr/bin/guile", &["guile", "-c", "(display 1)"], "inline"),
        ("/usr/bin/guile", &["guile", "-s", "x.scm"], "x.scm"),
        ("/usr/bin/expect", &["expect", "-f", "x.exp"], "x.exp"),
        ("/usr/bin/expect", &["expect", "-f", "-x.exp"], "-x.exp"),
        ("/usr/bin/expect", &["expect", "-c", "send a"], "inline"),
        ("/usr/bin/julia", &["julia", "--eval", "1"], "inline"),
        ("/usr/bin/julia", &["julia", "x.jl"], "x.jl"),
        ("/usr/bin/Rscript", &["Rscript", "-e", "1"], "inline"),
        ("/usr/bin/Rscript", &["Rscript", "x.R"], "x.R"),
        ("/usr/bin/node", &["node", "-p", "1"], "inline"),
        ("/usr/bin/tclsh", &["tclsh"], "input"),
        ("/usr/bin/true", &["true", "x"], "input"),
    ];
    for (program, args, script) in cases {
        assert_eq!(found(program, args), *script, "{args:?}");
    }
}

/// awk, sed and m4 with commands from a file of the child, not those the
/// system's scripts give them
#[test]
fn text_tools() {
    let policy = Policy::default();
    let session = "0::/user.slice/user-1001.slice/session-3.scope\n";
    let stopped = |command: &str| {
        let args: Vec<&str> = command.split(' ').collect();
        let program = format!("/usr/bin/{}", args[0]);
        match policy.check(&process(Some(&program), 0, session, &args), &place) {
            None => false,
            Some(Stop::Downloaded(name)) if name == "x" => true,
            Some(Stop::Code(name)) if name == args[0] => true,
            other => panic!("{command}: {other:?}"),
        }
    };
    for command in [
        "gawk -f /var/home/lea/x",
        "mawk -F : -v a=1 -f x data",
        "mawk -f/var/home/lea/x",
        "awk -W exec /var/home/lea/x",
        "awk -We x",
        "gawk -W exec=x",
        "gawk --file=x",
        "gawk --exec x",
        "gawk --e x",
        "gawk --i=x {}",
        "gawk -l x {}",
        "gawk --load=x {}",
        "gawk -E x",
        "gawk -i x {}",
        "gawk -f /usr/share/a.awk -f x",
        "sed -f x",
        "sed -nf x",
        "sed -n --fil x data",
        "sed data -e p -Ef x",
        "m4 x",
        "m4 -D a=1 /usr/share/a.m4 x",
        "m4 -- x",
        // Read from its input
        "gawk -f - x",
        "awk -f/dev/stdin",
        "awk -f /dev/fd/63",
        "sed -f /dev/stdin x",
        "sed -f - x",
        "m4 -",
        "m4 -D a=1",
    ] {
        assert!(stopped(command), "{command}");
    }
    for command in [
        "gawk {print} /var/home/lea/x",
        "mawk -F f {print} x",
        "awk {print} -f x",
        "gawk -f /usr/share/a.awk x",
        "gawk {print} -",
        "gawk -v e=x {print}",
        "gawk -l /usr/lib64/gawk/readfile.so {} x",
        "awk",
        "sed -n s/a/b/ x",
        "sed -i.f s/a/b/ x",
        "sed -if s/a/b/ x",
        "sed -e s/a/b/ -e p x",
        "sed -l 5 p x",
        "sed --expression=p x",
        "sed --follow-symlinks p x",
        "sed p -",
        "sed -- p x",
        "m4 -I x /usr/share/a.m4",
    ] {
        assert!(!stopped(command), "{command}");
    }
}

/// A process read from /proc: its program, its owner's, its command line,
/// whether it is in a sandbox, and where a file it names is
#[test]
fn reads_a_process() {
    use std::os::unix::fs::MetadataExt;
    let host = crate::host::Host::new("policy-process");
    let me = std::fs::metadata("/proc/self").unwrap().uid();
    let dir = host.path("/proc/42");
    std::fs::create_dir_all(&dir).unwrap();
    let program = std::fs::canonicalize("/usr/bin/true").unwrap();
    std::os::unix::fs::symlink(&program, dir.join("exe")).unwrap();
    std::os::unix::fs::symlink(&host.root, dir.join("root")).unwrap();
    std::fs::write(dir.join("cmdline"), "true\0--x\0\0").unwrap();
    std::fs::write(dir.join("cgroup"), "0::/user.slice/app.scope\n").unwrap();
    std::fs::write(dir.join("environ"), "LD_PRELOAD=/home/lea/a.so\0").unwrap();
    let process = Process::read(42, me).unwrap();
    assert_eq!(process.exe.as_deref(), Some(program.as_path()));
    assert_eq!(process.exe_owner, Some(0));
    assert_eq!(process.args, ["true", "--x"]);
    // (its own name can be empty)
    std::fs::write(dir.join("cmdline"), "\0/home/lea/x\0").unwrap();
    let nameless = Process::read(42, me).unwrap();
    assert_eq!(nameless.args, ["", "/home/lea/x"]);
    std::fs::write(dir.join("cmdline"), "\0").unwrap();
    assert!(Process::read(42, me).unwrap().args.is_empty());
    assert!(process.host_root && process.host_program);
    assert_eq!(process.loads, ["/home/lea/a.so"]);
    assert_eq!(process.cgroup, "0::/user.slice/app.scope\n");
    assert!(Process::read(42, me + 1).is_none());
    assert!(Process::read(43, me).is_none());
    assert_eq!(
        processes(me).iter().map(|p| p.pid).collect::<Vec<_>>(),
        [42]
    );
    // A program of the system under another root (unshare)
    std::fs::remove_file(dir.join("root")).unwrap();
    std::fs::create_dir_all(dir.join("root")).unwrap();
    let process = Process::read(42, me).unwrap();
    assert!(!process.host_root && process.host_program);
    assert_eq!(process.loads, ["/home/lea/a.so"]);
    // A program removed while running, in a sandbox
    std::fs::remove_file(dir.join("exe")).unwrap();
    std::os::unix::fs::symlink("/usr/bin/gone (deleted)", dir.join("exe")).unwrap();
    let process = Process::read(42, me).unwrap();
    assert_eq!(process.exe.as_deref(), Some(Path::new("/usr/bin/gone")));
    assert!(!process.host_root && !process.host_program);
    assert!(process.loads.is_empty());
    // Files it names: the system's (root's), its own, none
    std::fs::remove_dir_all(dir.join("root")).unwrap();
    std::os::unix::fs::symlink("/", dir.join("root")).unwrap();
    assert_eq!(process.place("/usr/bin/true"), Place::System);
    assert_eq!(process.place("/no/such/file"), Place::Missing);
    assert_eq!(process.place("/var/home/lea/x.py"), Place::Theirs);
    let cwd = host.path("/home/lea");
    std::fs::create_dir_all(&cwd).unwrap();
    std::fs::write(cwd.join("x.py"), "").unwrap();
    if me == 0 {
        std::os::unix::fs::chown(cwd.join("x.py"), Some(1002), None).unwrap();
    }
    assert_eq!(process.place("x.py"), Place::Missing);
    std::os::unix::fs::symlink(&cwd, dir.join("cwd")).unwrap();
    assert_eq!(process.place("x.py"), Place::Theirs);
    // (in a folder it can write to: its own, whether there or not)
    std::fs::remove_file(dir.join("cwd")).unwrap();
    std::os::unix::fs::symlink("/home/lea", dir.join("cwd")).unwrap();
    assert_eq!(process.place("y.py"), Place::Theirs);
    std::fs::remove_file(dir.join("cwd")).unwrap();
    std::os::unix::fs::symlink("/usr", dir.join("cwd")).unwrap();
    assert_eq!(process.place("bin/true"), Place::System);
    assert_eq!(process.place("no-such-file"), Place::Missing);
    // What it is given to read, and other names of any file
    for file in ["/dev/stdin", "../dev/fd/3", "/usr/../dev/stdin"] {
        assert_eq!(process.place(file), Place::Input, "{file}");
    }
    for file in [
        "/proc/self/fd/0",
        "/dev/../proc/self/cwd/x",
        "/usr/../home/lea/x",
    ] {
        assert_eq!(process.place(file), Place::Theirs, "{file}");
    }
    // A file of its own outside its folders (in a container's /opt), and a
    // program of its own: not the system's
    let game = host.write("/opt/game/start", "");
    if me == 0 {
        std::os::unix::fs::chown(&game, Some(1002), None).unwrap();
    }
    std::fs::remove_file(dir.join("root")).unwrap();
    std::os::unix::fs::symlink(&host.root, dir.join("root")).unwrap();
    assert_eq!(process.place("/opt/game/start"), Place::Theirs);
    // /dev/null has nothing to read, unless a file of its own took its place
    // (a file of root's stands for the device: a container's belongs to nobody)
    let null = host.path("/dev/null");
    std::fs::create_dir_all(null.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("/usr/bin/true", &null).unwrap();
    assert_eq!(process.place("/dev/null"), Place::System);
    std::fs::remove_file(&null).unwrap();
    std::os::unix::fs::symlink(&game, &null).unwrap();
    assert_eq!(process.place("/dev/null"), Place::Theirs);
    std::fs::remove_file(dir.join("exe")).unwrap();
    std::os::unix::fs::symlink(&game, dir.join("exe")).unwrap();
    let process = Process::read(42, me).unwrap();
    assert!(process.exe_owner != Some(0) && !process.host_program);
    // A program replaced while running: the file now at its path is another
    let gone = host.path("/tmp/prog (deleted)");
    std::fs::create_dir_all(gone.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&program, &gone).unwrap();
    let shell = std::fs::canonicalize("/bin/sh").unwrap();
    std::os::unix::fs::symlink(shell, host.path("/tmp/prog")).unwrap();
    std::fs::remove_file(dir.join("exe")).unwrap();
    std::os::unix::fs::symlink(&gone, dir.join("exe")).unwrap();
    let process = Process::read(42, me).unwrap();
    assert_eq!(process.exe, Some(host.path("/tmp/prog")));
    assert!(process.exe_owner == Some(0) && !process.host_program);
}
