// The system as the root programs see it: its files and the programs they
// start. In unit tests a folder of the test's own takes its place, with
// shell scripts for programs, so that the code that only touches the
// system is tested too. The stand-in is built only for tests: the
// "stand-in" feature, which this package's tests turn on (core/Cargo.toml).

#[cfg(not(any(test, feature = "stand-in")))]
pub use real::{
    carried, chown, env, fchown, file, input, lchown, lock_accounts, program, quit, set_xattr,
    signal, stdin, unlock_accounts, xattr,
};

mod real {
    use std::path::{Path, PathBuf};
    use std::process::Command;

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
    Host, Quit, carried, chown, env, fchown, file, in_english, input, lchown, left_out,
    lock_accounts, program, quit, set_xattr, signal, stdin, unlock_accounts, wait_for, xattr,
};

#[cfg(any(test, feature = "stand-in"))]
mod stand_in {
    use std::cell::RefCell;
    use std::path::{Path, PathBuf};
    use std::process::Command;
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
