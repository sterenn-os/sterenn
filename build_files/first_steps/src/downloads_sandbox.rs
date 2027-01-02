// The video tool's sandbox. yt-dlp, and the programs it starts (ffmpeg,
// Deno), only ever run in bubblewrap: the system's programs read-only, the
// network, one folder of the Downloads folder (the video's ".part" folder)
// and nothing else of the account: no home, no session bus, no display.
// A seccomp filter adds what bubblewrap leaves open: no local socket (the
// network namespace is shared, so abstract sockets would be reachable), no
// new namespace, no tracing of another process, none of the kernel's
// riskier calls. Under systemd it runs as a unit of its own in the
// account's session, with a ceiling on memory, processes and time.
// Without a filter for the processor, there is no video tool.

#![cfg_attr(not(target_arch = "x86_64"), allow(dead_code))]

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use sterenn_core::host;

/// Each run's own unit, under the session's manager
const UNIT: &str = "sterenn-downloads-video";
static RUNS: AtomicU64 = AtomicU64::new(0);

/// A run's ceilings
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Seconds before it is stopped, whatever it does
    pub seconds: u64,
}

/// What a run sees: the tool's folder (/tool), its own work folder (/work)
pub struct Sandbox<'a> {
    pub tool: &'a Path,
    pub work: &'a Path,
}

/// A run under way
pub struct Run {
    pub child: Child,
    unit: Option<String>,
}

impl Run {
    /// Starts yt-dlp with these options, for one link. It reads the link on
    /// its standard input: every account can read a program's arguments,
    /// and systemd writes a unit's in the journal
    pub fn start(
        sandbox: &Sandbox,
        link: &str,
        options: &[String],
        limits: Limits,
    ) -> std::io::Result<Run> {
        let filter = filter_file()?;
        let mut inner: Vec<String> = vec![
            "/bin/sh".into(),
            "-c".into(),
            // The filter's file becomes bwrap's descriptor 9
            "exec /usr/bin/bwrap --seccomp 9 \"$@\" 9<\"$0\"".into(),
            filter.to_string_lossy().into_owned(),
        ];
        inner.extend(bwrap_options(sandbox));
        inner.extend(yt_dlp_options(sandbox.tool));
        inner.extend(options.iter().cloned());
        inner.extend(["--batch-file".into(), "-".into()]);
        let (mut command, unit) = if under_systemd() {
            let unit = format!(
                "{UNIT}-{}-{}",
                std::process::id(),
                RUNS.fetch_add(1, Ordering::Relaxed)
            );
            let mut command = host::program("systemd-run");
            command.args(["--user", "--quiet", "--collect", "--pipe", "--wait"]);
            command.arg(format!("--unit={unit}"));
            command.arg("--description=Sterenn OS video download");
            // (the work folder: see bwrap_options)
            command.arg("--same-dir");
            for property in [
                "MemoryMax=3G".to_owned(),
                "TasksMax=256".to_owned(),
                "Nice=10".to_owned(),
                "CPUWeight=50".to_owned(),
                "NoNewPrivileges=yes".to_owned(),
                format!("RuntimeMaxSec={}", limits.seconds),
            ] {
                command.arg(format!("--property={property}"));
            }
            command.arg("--").args(&inner);
            (command, Some(unit))
        } else {
            let mut command = host::program(&inner[0]);
            command.args(&inner[1..]);
            (command, None)
        };
        command
            .current_dir(sandbox.work)
            .env_clear()
            .env("PATH", "/usr/bin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(runtime) = host::env("XDG_RUNTIME_DIR") {
            command.env("XDG_RUNTIME_DIR", runtime);
        }
        if let Some(bus) = host::env("DBUS_SESSION_BUS_ADDRESS") {
            command.env("DBUS_SESSION_BUS_ADDRESS", bus);
        }
        let mut child = command.spawn()?;
        if let Some(mut input) = child.stdin.take() {
            // (one that ended already has said why)
            let _ = writeln!(input, "{link}");
        }
        Ok(Run { child, unit })
    }

    /// Stops it now, with everything it started
    pub fn stop(&mut self) {
        if let Some(unit) = &self.unit {
            let _ = host::program("systemctl")
                .args(["--user", "stop", "--no-block", unit])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let _ = self.child.kill();
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            self.stop();
            let _ = self.child.wait();
        }
    }
}

/// How a run ended: its exit code, its last words (its JSON lines apart),
/// and whether it was stopped
pub struct Ended {
    pub code: Option<i32>,
    pub said: String,
    pub stopped: bool,
}

/// Runs the tool on a link to its end: each JSON line it prints goes to
/// `line`, the rest is kept for the end. `stop` is asked three times a
/// second, and the run stops after `seconds` whatever it does
pub fn drive(
    sandbox: &Sandbox,
    link: &str,
    options: &[String],
    seconds: u64,
    line: &mut (dyn FnMut(&str) + Send),
    stop: &dyn Fn() -> bool,
) -> Ended {
    let mut run = match Run::start(sandbox, link, options, Limits { seconds }) {
        Ok(run) => run,
        Err(error) => {
            return Ended {
                code: None,
                said: format!("the sandbox could not start: {error}"),
                stopped: false,
            };
        }
    };
    let said = Mutex::new(VecDeque::new());
    let keep = |text: &str| {
        let mut said = said.lock().unwrap_or_else(PoisonError::into_inner);
        said.push_back(text.chars().take(500).collect::<String>());
        if said.len() > 40 {
            said.pop_front();
        }
    };
    let stdout = run.child.stdout.take();
    let stderr = run.child.stderr.take();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let mut stopped = false;
    let mut code = None;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            if let Some(stderr) = stderr {
                for text in BufReader::new(stderr).lines().map_while(Result::ok) {
                    keep(&text);
                }
            }
        });
        scope.spawn(|| {
            let Some(stdout) = stdout else {
                return;
            };
            // A line has a limit: what comes beyond it is the page's, not ours
            let mut reader = BufReader::new(stdout.take(64 * 1024 * 1024));
            let mut text = String::new();
            while matches!(reader.read_line(&mut text), Ok(read) if read > 0) {
                let trimmed = text.trim_end();
                if trimmed.starts_with('{') {
                    line(trimmed);
                } else if !trimmed.is_empty() {
                    keep(trimmed);
                }
                text.clear();
            }
        });
        loop {
            match run.child.try_wait() {
                Ok(Some(status)) => {
                    code = status.code();
                    break;
                }
                Ok(None) => {}
                Err(_) => break,
            }
            if !stopped && (stop() || Instant::now() >= deadline) {
                stopped = true;
                run.stop();
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
    let said = said
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .cloned()
        .collect::<Vec<_>>()
        .join("\n");
    Ended {
        code,
        said,
        stopped,
    }
}

/// The engine runs as a unit of the session (sterenn-downloads.service):
/// each run then gets a unit of its own. By hand (the tests), bwrap alone.
fn under_systemd() -> bool {
    host::env("INVOCATION_ID").is_some()
}

/// Runs left by an engine that stopped short
pub fn stop_leftovers() {
    if under_systemd() {
        let _ = host::program("systemctl")
            .args(["--user", "stop", "--no-block", &format!("{UNIT}-*.service")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// What bubblewrap gives the run: the system's programs and libraries,
/// read-only, and what the network needs from /etc. A home of its own in
/// memory. The tool, read-only. The work folder, which has the video's
/// title: named as the current folder, since every account can read a
/// program's arguments
fn bwrap_options(sandbox: &Sandbox) -> Vec<String> {
    let mut options: Vec<String> = [
        "--unshare-all",
        "--share-net",
        "--die-with-parent",
        "--new-session",
        "--cap-drop",
        "ALL",
        "--ro-bind",
        "/usr",
        "/usr",
        "--symlink",
        "usr/bin",
        "/bin",
        "--symlink",
        "usr/sbin",
        "/sbin",
        "--symlink",
        "usr/lib",
        "/lib",
        "--symlink",
        "usr/lib64",
        "/lib64",
        "--proc",
        "/proc",
        "--dev",
        "/dev",
        "--tmpfs",
        "/tmp",
    ]
    .iter()
    .map(|option| (*option).to_owned())
    .collect();
    // Certificates, the system's crypto policy, the name server, where the
    // libraries are (without it ffmpeg is not found)
    for path in [
        "/etc/ssl",
        "/etc/pki",
        "/etc/crypto-policies",
        "/etc/resolv.conf",
        "/etc/hosts",
        "/etc/ld.so.cache",
        "/etc/alternatives",
    ] {
        options.extend(["--ro-bind-try".into(), path.into(), path.into()]);
    }
    options.extend([
        "--ro-bind".into(),
        sandbox.tool.to_string_lossy().into_owned(),
        "/tool".into(),
        "--bind".into(),
        ".".into(),
        "/work".into(),
        "--chdir".into(),
        "/work".into(),
        "--clearenv".into(),
    ]);
    for (name, value) in [
        ("PATH", "/usr/bin"),
        ("HOME", "/tmp"),
        ("LANG", "C.UTF-8"),
        ("XDG_CACHE_HOME", "/tmp/cache"),
        ("DENO_DIR", "/tmp/deno"),
        ("PYTHONDONTWRITEBYTECODE", "1"),
    ] {
        options.extend(["--setenv".into(), name.into(), value.into()]);
    }
    options
}

/// yt-dlp itself, with what never changes: no configuration, plugins or
/// cache of the account, no update of its own (the service updates it), no
/// command run after a download. Deno when it is there
fn yt_dlp_options(tool: &Path) -> Vec<String> {
    let mut options: Vec<String> = [
        "python3",
        "-I",
        "/tool/yt-dlp",
        "--ignore-config",
        "--no-update",
        "--no-cache-dir",
        "--no-plugin-dirs",
        "--no-exec",
        "--no-mtime",
        "--color",
        "never",
        "--socket-timeout",
        "30",
    ]
    .iter()
    .map(|option| (*option).to_owned())
    .collect();
    if tool.join("deno").is_file() {
        options.extend(["--js-runtimes".into(), "deno:/tool/deno".into()]);
    }
    options
}

/// The filter's file, written once in the account's runtime folder
fn filter_file() -> std::io::Result<PathBuf> {
    let folder = host::env("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(std::env::temp_dir)
        .join("sterenn-downloads");
    filter_file_in(&folder)
}

/// (one at a time: a look at a page starts two runs side by side)
fn filter_file_in(folder: &Path) -> std::io::Result<PathBuf> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    std::fs::create_dir_all(folder)?;
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(0o700))?;
    let path = folder.join("video.bpf");
    let program = filter().ok_or_else(|| std::io::Error::other("no filter for this processor"))?;
    if std::fs::read(&path).ok().as_deref() != Some(program.as_slice()) {
        let _ = std::fs::remove_file(&path);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&path)?
            .write_all(&program)?;
    }
    Ok(path)
}

// The seccomp filter, as the kernel reads it: classic BPF instructions
const LOAD: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
const JUMP_IF: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
const JUMP_ABOVE: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
const JUMP_BITS: u16 = 0x45; // BPF_JMP | BPF_JSET | BPF_K
const RETURN: u16 = 0x06; // BPF_RET | BPF_K
const ALLOW: u32 = 0x7fff_0000;
const KILL: u32 = 0x8000_0000;
const ERRNO: u32 = 0x0005_0000;
/// Where seccomp_data holds the call's number, the processor, the first
/// argument
const NR: u32 = 0;
const ARCH: u32 = 4;
const ARG0: u32 = 16;

#[cfg(target_arch = "x86_64")]
mod calls {
    pub const ARCH: u32 = 0xc000_003e;
    pub const SOCKET: i64 = libc::SYS_socket;
    pub const CLONE: i64 = libc::SYS_clone;
    pub const CLONE3: i64 = libc::SYS_clone3;
    /// Refused outright: namespaces and mounts, tracing, the kernel's
    /// keys, eBPF, performance events, page faults, kexec, modules, io_uring,
    /// the kernel's messages, accounting and restarts
    pub const REFUSED: &[i64] = &[
        libc::SYS_unshare,
        libc::SYS_setns,
        libc::SYS_mount,
        libc::SYS_umount2,
        libc::SYS_pivot_root,
        libc::SYS_chroot,
        libc::SYS_ptrace,
        libc::SYS_process_vm_readv,
        libc::SYS_process_vm_writev,
        libc::SYS_keyctl,
        libc::SYS_add_key,
        libc::SYS_request_key,
        libc::SYS_bpf,
        libc::SYS_perf_event_open,
        libc::SYS_userfaultfd,
        libc::SYS_kexec_load,
        libc::SYS_kexec_file_load,
        libc::SYS_init_module,
        libc::SYS_finit_module,
        libc::SYS_delete_module,
        libc::SYS_open_tree,
        libc::SYS_move_mount,
        libc::SYS_fsopen,
        libc::SYS_fsconfig,
        libc::SYS_fsmount,
        libc::SYS_fspick,
        libc::SYS_mount_setattr,
        libc::SYS_io_uring_setup,
        libc::SYS_io_uring_enter,
        libc::SYS_io_uring_register,
        libc::SYS_syslog,
        libc::SYS_acct,
        libc::SYS_reboot,
    ];
}

/// The new namespaces clone() could ask for
const CLONE_NEW: u32 = 0x7e02_0080;
const AF_INET: u32 = 2;
const AF_INET6: u32 = 10;

fn op(code: u16, jt: u8, jf: u8, k: u32) -> [u8; 8] {
    let mut bytes = [0; 8];
    bytes[..2].copy_from_slice(&code.to_ne_bytes());
    bytes[2] = jt;
    bytes[3] = jf;
    bytes[4..].copy_from_slice(&k.to_ne_bytes());
    bytes
}

/// The program: another processor's calls end the process. The calls
/// refused fail with EPERM. socket() only for the network (IPv4, IPv6).
/// clone() without new namespaces. clone3() says it does not exist, so
/// that the C library falls back on clone()
#[cfg(target_arch = "x86_64")]
pub fn filter() -> Option<Vec<u8>> {
    let mut program: Vec<[u8; 8]> = vec![
        op(LOAD, 0, 0, ARCH),
        op(JUMP_IF, 1, 0, calls::ARCH),
        op(RETURN, 0, 0, KILL),
        op(LOAD, 0, 0, NR),
        // The x32 calls
        op(JUMP_ABOVE, 0, 1, 0x4000_0000),
        op(RETURN, 0, 0, KILL),
    ];
    for call in calls::REFUSED {
        program.push(op(JUMP_IF, 0, 1, *call as u32));
        program.push(op(RETURN, 0, 0, ERRNO | libc::EPERM as u32));
    }
    program.push(op(JUMP_IF, 0, 1, calls::CLONE3 as u32));
    program.push(op(RETURN, 0, 0, ERRNO | libc::ENOSYS as u32));
    program.extend([
        op(JUMP_IF, 0, 5, calls::SOCKET as u32),
        op(LOAD, 0, 0, ARG0),
        op(JUMP_IF, 2, 0, AF_INET),
        op(JUMP_IF, 1, 0, AF_INET6),
        op(RETURN, 0, 0, ERRNO | libc::EAFNOSUPPORT as u32),
        op(RETURN, 0, 0, ALLOW),
    ]);
    program.extend([
        op(JUMP_IF, 0, 4, calls::CLONE as u32),
        op(LOAD, 0, 0, ARG0),
        op(JUMP_BITS, 0, 1, CLONE_NEW),
        op(RETURN, 0, 0, ERRNO | libc::EPERM as u32),
        op(RETURN, 0, 0, ALLOW),
    ]);
    program.push(op(RETURN, 0, 0, ALLOW));
    Some(program.concat())
}

/// Another processor: no filter written for it, so no video tool
#[cfg(not(target_arch = "x86_64"))]
pub fn filter() -> Option<Vec<u8>> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn the_filter_ends_with_allow_and_jumps_stay_inside() {
        let program = filter().unwrap();
        assert_eq!(program.len() % 8, 0);
        let ops: Vec<&[u8]> = program.chunks(8).collect();
        let last = ops.last().unwrap();
        assert_eq!(u16::from_ne_bytes([last[0], last[1]]), RETURN);
        for (at, op) in ops.iter().enumerate() {
            let code = u16::from_ne_bytes([op[0], op[1]]);
            if code & 0x07 == 0x05 {
                // A jump lands on an instruction of the program
                assert!(at + 1 + usize::from(op[2].max(op[3])) < ops.len());
            }
        }
        // Under the kernel's limit of 4096 instructions
        assert!(ops.len() < 200);
    }

    /// A look at a page starts two runs side by side: both get the whole
    /// filter, the first time too
    #[cfg(target_arch = "x86_64")]
    #[test]
    fn runs_side_by_side_get_the_same_filter() {
        let folder = std::env::temp_dir().join(format!("sterenn-filter-{}", std::process::id()));
        let whole = filter().unwrap();
        for _ in 0..200 {
            let _ = std::fs::remove_dir_all(&folder);
            let together = std::sync::Barrier::new(4);
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        together.wait();
                        let path = filter_file_in(&folder).unwrap();
                        assert_eq!(std::fs::read(path).unwrap(), whole);
                    });
                }
            });
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_sandbox_sees_only_its_folders() {
        let options = bwrap_options(&Sandbox {
            tool: Path::new("/var/lib/sterenn-video-tool/tools/1"),
            work: Path::new("/home/a/Downloads/x.mp4.part"),
        });
        let text = options.join(" ");
        assert!(text.contains("--ro-bind /usr /usr"));
        assert!(text.contains("--bind . /work"));
        assert!(!text.contains("x.mp4"), "the video's title is an argument");
        assert!(text.contains("--unshare-all --share-net"));
        assert!(!text.contains("--bind /home/a "));
        assert!(!text.contains("/run/user"));
        let yt_dlp = yt_dlp_options(Path::new("/nowhere")).join(" ");
        assert!(yt_dlp.contains("--ignore-config") && yt_dlp.contains("--no-exec"));
        assert!(!yt_dlp.contains("deno"));
    }
}
