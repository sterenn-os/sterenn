// The system as the root programs see it: its files and the programs they
// start. In unit tests a folder of the test's own takes its place, with
// shell scripts for programs, so that the code that only touches the
// system is tested too. The stand-in is built only for tests: the
// "stand-in" feature, which this package's tests turn on (core/Cargo.toml).

#[cfg(not(any(test, feature = "stand-in")))]
pub use real::{
    carried, chown, env, exchange, fchown, file, input, lchown, lock_accounts, program, quit,
    replaced_by, set_xattr, settle, signal, stdin, try_lock, unlock_accounts, waited, xattr,
};

/// A file system whose writes `settle` puts where GRUB reads them
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FileSystem {
    Ext4,
    Btrfs,
}

mod real {
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitStatus};

    /// A file or folder of the system
    pub fn file(path: &str) -> PathBuf {
        PathBuf::from(path)
    }

    /// A program to start, as Command::new takes it
    pub fn program(name: &str) -> Command {
        Command::new(name)
    }

    /// A variable of the program's environment
    pub fn env(name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    /// What a new thread runs. In tests it sees the stand-in of the thread
    /// that starts it
    pub fn carried<T>(run: impl FnOnce() -> T) -> impl FnOnce() -> T {
        run
    }

    /// Ends the program, all well
    pub fn quit() -> ! {
        std::process::exit(0)
    }

    /// Another program takes the place of this one: the same process, which
    /// keeps what it started. Comes back only when it could not start
    pub fn replaced_by(program: &mut Command) -> std::io::Error {
        std::os::unix::process::CommandExt::exec(program)
    }

    /// How a program that this one started ended, once it does. None: it is
    /// not there
    pub fn waited(pid: u32) -> Option<ExitStatus> {
        let pid = i32::try_from(pid).ok().filter(|pid| *pid > 0)?;
        let mut status = 0;
        loop {
            // SAFETY: a plain integer, and one that the call writes
            let ended = unsafe { waitpid(pid, &raw mut status, 0) };
            if ended == pid {
                return Some(std::os::unix::process::ExitStatusExt::from_raw(status));
            }
            if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
                return None;
            }
        }
    }

    /// What the program was given on its standard input
    pub fn input() -> Option<String> {
        let mut text = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut text).ok()?;
        Some(text)
    }

    /// The standard input, to read as it comes
    pub fn stdin() -> Box<dyn std::io::Read + Send> {
        Box::new(std::io::stdin())
    }

    unsafe extern "C" {
        fn kill(pid: i32, signal: i32) -> i32;
        fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
        fn lckpwdf() -> i32;
        fn ulckpwdf() -> i32;
        fn setxattr(
            path: *const std::ffi::c_char,
            name: *const std::ffi::c_char,
            value: *const std::ffi::c_void,
            size: usize,
            flags: i32,
        ) -> i32;
        fn getxattr(
            path: *const std::ffi::c_char,
            name: *const std::ffi::c_char,
            value: *mut std::ffi::c_void,
            size: usize,
        ) -> isize;
        fn renameat2(
            folder: i32,
            path: *const std::ffi::c_char,
            new_folder: i32,
            new_path: *const std::ffi::c_char,
            flags: u32,
        ) -> i32;
        fn syncfs(file: i32) -> i32;
        fn ioctl(file: i32, request: std::ffi::c_ulong, ...) -> i32;
        fn fcntl(file: i32, command: i32, ...) -> i32;
    }

    /// A lock as fcntl takes it (struct flock, on 64-bit systems)
    #[repr(C)]
    struct Flock {
        kind: i16,
        whence: i16,
        start: i64,
        length: i64,
        pid: i32,
    }

    /// Sends a signal to a process
    pub fn signal(pid: u32, signal: i32) {
        if let Ok(pid) = i32::try_from(pid) {
            // SAFETY: kill() takes plain integers
            unsafe { kill(pid, signal) };
        }
    }

    /// Gives a file its owner and group, as root does
    pub fn chown(path: &Path, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        std::os::unix::fs::chown(path, uid, gid)
    }

    /// The same for an open file, whatever its name leads to since
    pub fn fchown(file: &std::fs::File, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        std::os::unix::fs::fchown(file, uid, gid)
    }

    /// Sets an extended attribute of a file (an ACL: system.posix_acl_access)
    pub fn set_xattr(path: &Path, name: &str, value: &[u8]) -> std::io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
        let name = std::ffi::CString::new(name)?;
        // SAFETY: two NUL-terminated strings and a buffer of the size given
        let done = unsafe {
            setxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_ptr().cast(),
                value.len(),
                0,
            )
        };
        if done == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    /// An extended attribute of a file, at most the kernel's 64 KiB (None:
    /// it has no such one)
    pub fn xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
        let name = std::ffi::CString::new(name).ok()?;
        let mut value = vec![0u8; 64 * 1024];
        // SAFETY: two NUL-terminated strings and a buffer of the size given
        let size = unsafe {
            getxattr(
                path.as_ptr(),
                name.as_ptr(),
                value.as_mut_ptr().cast(),
                value.len(),
            )
        };
        value.truncate(usize::try_from(size).ok()?);
        Some(value)
    }

    /// Gives each of two files the other's name, in one step
    pub fn exchange(one: &Path, other: &Path) -> std::io::Result<()> {
        use std::os::unix::ffi::OsStrExt;
        const AT_FDCWD: i32 = -100;
        const RENAME_EXCHANGE: u32 = 2;
        let one = std::ffi::CString::new(one.as_os_str().as_bytes())?;
        let other = std::ffi::CString::new(other.as_os_str().as_bytes())?;
        // SAFETY: two NUL-terminated strings
        done(unsafe {
            renameat2(
                AT_FDCWD,
                one.as_ptr(),
                AT_FDCWD,
                other.as_ptr(),
                RENAME_EXCHANGE,
            )
        })
    }

    /// Everything written so far on a folder's file system, at its place on
    /// the disk. A program that starts before the system (GRUB) reads
    /// neither ext4's journal nor btrfs's log.
    pub fn settle(folder: &std::fs::File, kind: super::FileSystem) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        /// Empties the journal: its writes go to their places (linux/ext4.h)
        const EXT4_IOC_CHECKPOINT: std::ffi::c_ulong = 0x4004_662b;
        // SAFETY: an open file (btrfs ends its transaction here)
        done(unsafe { syncfs(folder.as_raw_fd()) })?;
        if kind == super::FileSystem::Btrfs {
            return Ok(());
        }
        let flags = 0u32;
        // SAFETY: an open file, and the 32-bit number this request reads
        done(unsafe {
            ioctl(
                folder.as_raw_fd(),
                EXT4_IOC_CHECKPOINT,
                std::ptr::from_ref(&flags),
            )
        })
    }

    /// Locks an open file for this program alone, as libostree does (an
    /// "open file description" lock, which flock() does not see), until the
    /// file is closed: false when another program holds it
    pub fn try_lock(file: &std::fs::File) -> std::io::Result<bool> {
        use std::os::fd::AsRawFd;
        const F_OFD_SETLK: i32 = 37;
        const F_WRLCK: i16 = 1;
        // The whole file. The kernel asks for no process here
        let lock = Flock {
            kind: F_WRLCK,
            whence: 0,
            start: 0,
            length: 0,
            pid: 0,
        };
        // SAFETY: an open file, and a struct flock that outlives the call
        match done(unsafe { fcntl(file.as_raw_fd(), F_OFD_SETLK, std::ptr::from_ref(&lock)) }) {
            Ok(()) => Ok(true),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Ok(false),
            Err(error) => Err(error),
        }
    }

    /// What a call that answers 0 when it went well says
    fn done(answer: i32) -> std::io::Result<()> {
        if answer == 0 {
            Ok(())
        } else {
            Err(std::io::Error::last_os_error())
        }
    }

    /// Gives a link its owner and group, never what it points to
    pub fn lchown(path: &Path, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        std::os::unix::fs::lchown(path, uid, gid)
    }

    /// Takes the lock of the account files (lckpwdf), as useradd does:
    /// whether it was taken (it waits 15 s at most)
    pub fn lock_accounts() -> bool {
        // SAFETY: no argument
        unsafe { lckpwdf() == 0 }
    }

    pub fn unlock_accounts() {
        // SAFETY: no argument
        unsafe { ulckpwdf() };
    }
}

#[cfg(any(test, feature = "stand-in"))]
pub use stand_in::{
    Host, Quit, carried, chown, env, exchange, fchown, file, in_english, input, lchown, left_out,
    lock_accounts, program, quit, replaced_by, set_xattr, settle, signal, stdin, try_lock,
    unlock_accounts, wait_for, waited, xattr,
};

#[cfg(any(test, feature = "stand-in"))]
mod stand_in {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::process::{Command, ExitStatus};
    use std::sync::OnceLock;

    thread_local! {
        static ROOT: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
        static ENV: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
        static INPUT: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// The host of every thread of the process (Host::everywhere)
    static EVERYWHERE: OnceLock<PathBuf> = OnceLock::new();

    /// What `quit` unwinds with, for the test to catch
    pub struct Quit;

    /// The program ends, not the test: the test goes on from where it
    /// catches `Quit`
    pub fn quit() -> ! {
        if root().is_none() {
            super::real::quit();
        }
        std::panic::resume_unwind(Box::new(Quit))
    }

    /// Started beside the test, which goes on
    pub fn replaced_by(program: &mut Command) -> std::io::Error {
        if root().is_none() {
            return super::real::replaced_by(program);
        }
        let started = program.spawn();
        started.map_or_else(|error| error, |_| std::io::Error::other("still the test"))
    }

    // Without a Host, the real system, as outside tests: the tests of the
    // programs that do not use one read the files they always read

    pub fn input() -> Option<String> {
        if here().is_none() {
            return super::real::input();
        }
        INPUT.with(|input| input.borrow().clone())
    }

    /// The host's input, as a stream (empty when none was set)
    pub fn stdin() -> Box<dyn std::io::Read + Send> {
        if here().is_none() {
            return super::real::stdin();
        }
        let text = INPUT
            .with(|input| input.borrow().clone())
            .unwrap_or_default();
        Box::new(std::io::Cursor::new(text.into_bytes()))
    }

    pub fn waited(pid: u32) -> Option<ExitStatus> {
        super::real::waited(pid)
    }

    pub fn env(name: &str) -> Option<String> {
        if here().is_none() {
            return super::real::env(name);
        }
        ENV.with(|env| {
            env.borrow()
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        })
    }

    /// The folder of this thread's own host
    fn here() -> Option<PathBuf> {
        ROOT.with(|root| root.borrow().clone())
    }

    pub fn carried<T>(run: impl FnOnce() -> T) -> impl FnOnce() -> T {
        let root = here();
        let env = ENV.with(|env| env.borrow().clone());
        move || {
            ROOT.with(|current| *current.borrow_mut() = root);
            ENV.with(|current| *current.borrow_mut() = env);
            super::real::carried(run)()
        }
    }

    fn root() -> Option<PathBuf> {
        here().or_else(|| EVERYWHERE.get().cloned())
    }

    pub fn file(path: &str) -> PathBuf {
        match root() {
            Some(root) => root.join(path.trim_start_matches('/')),
            None => super::real::file(path),
        }
    }

    /// Noted in the host's calls, "chown <uid>:<gid> <path>" ("-" for one
    /// kept), and left as it is: the tests need not run as root
    pub fn chown(path: &Path, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        let Some(root) = root() else {
            return super::real::chown(path, uid, gid);
        };
        note(&root, &owner_call("chown", &root, path, uid, gid))
    }

    /// Noted as chown is, with the open file's path
    pub fn fchown(file: &std::fs::File, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        use std::os::fd::AsRawFd;
        let Some(root) = root() else {
            return super::real::fchown(file, uid, gid);
        };
        let path = std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))?;
        note(&root, &owner_call("chown", &root, &path, uid, gid))
    }

    /// Noted in the host's calls, "setxattr <name> <path>". An ACL is not
    /// set: the test's file system may have none. Refused as such a file
    /// system does when the host takes none (Host::set_xattrs)
    pub fn set_xattr(path: &Path, name: &str, value: &[u8]) -> std::io::Result<()> {
        let Some(root) = root() else {
            return super::real::set_xattr(path, name, value);
        };
        if root.join("no-xattrs").exists() {
            return Err(std::io::ErrorKind::Unsupported.into());
        }
        let seen = path
            .strip_prefix(&root)
            .map_or(path.to_path_buf(), |inside| Path::new("/").join(inside));
        note(&root, &format!("setxattr {name} {}", seen.display()))?;
        if name.starts_with("user.") {
            super::real::set_xattr(path, name, value)?;
        }
        Ok(())
    }

    pub fn xattr(path: &Path, name: &str) -> Option<Vec<u8>> {
        super::real::xattr(path, name)
    }

    /// Noted as chown is, as "lchown"
    pub fn lchown(path: &Path, uid: Option<u32>, gid: Option<u32>) -> std::io::Result<()> {
        let Some(root) = root() else {
            return super::real::lchown(path, uid, gid);
        };
        note(&root, &owner_call("lchown", &root, path, uid, gid))
    }

    /// Noted, "exchange <path> <path>", and done. Refused once the host
    /// refuses it (Host::refuse)
    pub fn exchange(one: &Path, other: &Path) -> std::io::Result<()> {
        if let Some(root) = root() {
            let seen = |path: &Path| match path.strip_prefix(&root) {
                Ok(inside) => format!("/{}", inside.display()),
                Err(_) => path.display().to_string(),
            };
            let line = format!("exchange {} {}", seen(one), seen(other));
            note_unless_refused(&root, &line)?;
        }
        super::real::exchange(one, other)
    }

    /// Noted, "settle Ext4", and nothing more: a test's folder can be on any
    /// file system. Refused once the host refuses it (Host::refuse)
    pub fn settle(folder: &std::fs::File, kind: super::FileSystem) -> std::io::Result<()> {
        match root() {
            Some(root) => note_unless_refused(&root, &format!("settle {kind:?}")),
            None => super::real::settle(folder, kind),
        }
    }

    /// Noted, "lock", and taken like the real one: a test's file can be
    pub fn try_lock(file: &std::fs::File) -> std::io::Result<bool> {
        if let Some(root) = root() {
            note_unless_refused(&root, "lock")?;
        }
        super::real::try_lock(file)
    }

    /// Notes a call, or refuses it: the host's file "refused" holds the
    /// start of the calls it refuses, and how many of them pass first
    fn note_unless_refused(root: &Path, line: &str) -> std::io::Result<()> {
        let refused = std::fs::read_to_string(root.join("refused")).unwrap_or_default();
        if let Some((passes, call)) = refused.split_once(' ')
            && line.starts_with(call)
        {
            let calls = std::fs::read_to_string(root.join("calls")).unwrap_or_default();
            let passed = calls.lines().filter(|line| line.starts_with(call)).count();
            if passes.parse() == Ok(passed) {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
        }
        note(root, line)
    }

    /// Noted, "lckpwdf", and taken: the host's account files are the test's
    pub fn lock_accounts() -> bool {
        match root() {
            Some(root) => note(&root, "lckpwdf").is_ok(),
            None => super::real::lock_accounts(),
        }
    }

    pub fn unlock_accounts() {
        match root() {
            Some(root) => note(&root, "ulckpwdf").unwrap(),
            None => super::real::unlock_accounts(),
        }
    }

    /// Noted in the host's calls, "kill -<signal> <pid>", and not sent: the
    /// processes of a test's /proc are not real ones
    pub fn signal(pid: u32, signal: i32) {
        match root() {
            Some(root) => note(&root, &format!("kill -{signal} {pid}")).unwrap(),
            None => super::real::signal(pid, signal),
        }
    }

    /// "<call> <uid>:<gid> <path>", the path as the system names it
    fn owner_call(
        call: &str,
        root: &Path,
        path: &Path,
        uid: Option<u32>,
        gid: Option<u32>,
    ) -> String {
        let id = |id: Option<u32>| id.map_or("-".to_owned(), |id| id.to_string());
        let seen = path
            .strip_prefix(root)
            .map_or(path.to_path_buf(), |inside| Path::new("/").join(inside));
        format!("{call} {}:{} {}", id(uid), id(gid), seen.display())
    }

    fn note(root: &Path, line: &str) -> std::io::Result<()> {
        let mut calls = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(root.join("calls"))?;
        std::io::Write::write_all(&mut calls, format!("{line}\n").as_bytes())
    }

    /// The host's script for `name`, by its file name (none: it fails to
    /// start, as a missing program would). Run through sh, so that a
    /// script still being written by another test's thread is never run.
    pub fn program(name: &str) -> Command {
        let Some(root) = root() else {
            return super::real::program(name);
        };
        let name = Path::new(name)
            .file_name()
            .map_or(name.into(), |name| name.to_string_lossy());
        let script = root.join("bin").join(name.as_ref());
        if !script.exists() {
            return Command::new(root.join("bin").join("missing").join(name.as_ref()));
        }
        let mut command = Command::new("/bin/sh");
        // (never the test's own input, which may never end)
        command.arg(script).stdin(std::process::Stdio::null());
        command
    }

    /// Waits for what another thread does, and fails the test when it does
    /// not come, rather than wait for ever
    pub fn wait_for(what: &str, come: impl Fn() -> bool) {
        let limit = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while !come() {
            assert!(std::time::Instant::now() < limit, "still waiting: {what}");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// What a test cannot try on this computer: said, and refused where the
    /// image is built (Containerfile.helpers), which tries everything
    pub fn left_out(what: &str) {
        let all = super::real::env("STERENN_ALL_TESTS").is_some();
        assert!(!all, "not tested: {what}");
        eprintln!("not tested: {what}");
    }

    /// Whether a test can compare the texts with the English ones, with the
    /// language they are in (i18n::language)
    pub fn in_english(language: Option<&str>) -> bool {
        if let Some(language) = language {
            left_out(&format!(
                "the English texts, in a session in \"{language}\""
            ));
        }
        language.is_none()
    }

    /// A folder standing in for the system, for the test (thread) that made
    /// it (`new`), or for every thread of a process of its own (`everywhere`).
    /// Gone with it
    pub struct Host {
        pub root: PathBuf,
    }

    impl Host {
        fn made(name: &str) -> Host {
            let root =
                std::env::temp_dir().join(format!("sterenn-host-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("bin")).unwrap();
            Host { root }
        }

        /// With the environment and the input of the process
        pub fn everywhere(name: &str) -> Host {
            let host = Host::made(name);
            EVERYWHERE.set(host.root.clone()).unwrap();
            host
        }

        pub fn new(name: &str) -> Host {
            let host = Host::made(name);
            ROOT.with(|current| *current.borrow_mut() = Some(host.root.clone()));
            // A home of its own: without one, the tests would share the
            // files of the real root folder
            host.set_env("HOME", &host.path("/home/lea").to_string_lossy());
            host
        }

        /// A file of this system, written with its folders
        pub fn write(&self, path: &str, contents: &str) -> PathBuf {
            let at = file(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, contents).unwrap();
            at
        }

        /// A program of this system: `script` runs after its arguments are
        /// noted in the host's list of calls, $ROOT being the host's folder
        pub fn program(&self, name: &str, script: &str) {
            let text = format!(
                "ROOT='{}'\nprintf '%s\\n' \"{name} $*\" >> \"$ROOT/calls\"\n{script}\n",
                self.root.display()
            );
            std::fs::write(self.root.join("bin").join(name), text).unwrap();
        }

        /// Whether the file system takes extended attributes, ACLs among
        /// them (it does at first)
        pub fn set_xattrs(&self, taken: bool) {
            let marker = self.root.join("no-xattrs");
            if taken {
                let _ = std::fs::remove_file(marker);
            } else {
                std::fs::write(marker, "").unwrap();
            }
        }

        /// Refuses the calls that start with `call` ("settle"), once
        /// `passes` of them went well
        pub fn refuse(&self, call: &str, passes: usize) {
            std::fs::write(self.root.join("refused"), format!("{passes} {call}")).unwrap();
        }

        /// A variable of the program's environment, set
        pub fn set_env(&self, name: &str, value: &str) {
            self.unset_env(name);
            ENV.with(|env| {
                env.borrow_mut().push((name.to_owned(), value.to_owned()));
            });
        }

        /// A variable the program does not have
        pub fn unset_env(&self, name: &str) {
            ENV.with(|env| env.borrow_mut().retain(|(key, _)| key != name));
        }

        /// What the program finds on its standard input
        pub fn set_input(&self, text: &str) {
            INPUT.with(|input| *input.borrow_mut() = Some(text.to_owned()));
        }

        /// The programs started so far, one line each: name and arguments
        pub fn calls(&self) -> Vec<String> {
            std::fs::read_to_string(self.root.join("calls"))
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect()
        }

        /// Where a file of this system is
        pub fn path(&self, path: &str) -> PathBuf {
            self.root.join(path.trim_start_matches('/'))
        }

        pub fn exists(&self, path: &str) -> bool {
            self.path(path).exists()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            ROOT.with(|current| *current.borrow_mut() = None);
            ENV.with(|env| env.borrow_mut().clear());
            INPUT.with(|input| *input.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_host_stands_in_for_files_and_programs() {
        let host = Host::new("self");
        assert_eq!(file("/etc/machine-id"), host.root.join("etc/machine-id"));
        host.program("mount", "exit 3");
        let status = program("mount")
            .args(["-o", "nosymfollow"])
            .status()
            .unwrap();
        assert_eq!(status.code(), Some(3));
        assert_eq!(host.calls(), ["mount -o nosymfollow"]);
        assert!(program("umount").status().is_err());
        // Programs named by their path are the host's too
        assert_eq!(program("/usr/bin/mount").status().unwrap().code(), Some(3));
        host.write("/run/x/state", "1");
        assert!(host.exists("/run/x/state"));
        chown(&file("/run/x/state"), Some(0), None).unwrap();
        assert_eq!(host.calls()[2], "chown 0:- /run/x/state");
        // Gone with the host: the real system again
        drop(host);
        assert_eq!(file("/etc/machine-id"), PathBuf::from("/etc/machine-id"));
        assert_eq!(env("PATH"), std::env::var("PATH").ok());
    }
}
