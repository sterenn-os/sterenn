// Windows that one shortcut opens and closes (the keyboard shortcuts sheet,
// Super + F1; the quick menu, Super + Alt + Space): the second press closes
// the open one instead of opening another.

use std::path::PathBuf;

/// The window already open (its process number in the runtime folder, still
/// running with `flag`): close it and say so; otherwise note this one
pub fn close_if_open(name: &str, flag: &str) -> bool {
    let Some(runtime) = crate::host::env("XDG_RUNTIME_DIR") else {
        return false;
    };
    let file = PathBuf::from(runtime).join(format!("{name}.pid"));
    let open = std::fs::read_to_string(&file)
        .ok()
        .and_then(|pid| pid.trim().parse::<u32>().ok())
        .filter(|pid| {
            *pid != std::process::id()
                && std::fs::read(format!("/proc/{pid}/cmdline")).is_ok_and(|cmdline| {
                    cmdline
                        .split(|byte| *byte == 0)
                        .any(|arg| arg == flag.as_bytes())
                })
        });
    if let Some(pid) = open {
        let closed = crate::host::program("kill")
            .arg(pid.to_string())
            .status()
            .is_ok_and(|status| status.success());
        if closed {
            return true;
        }
    }
    let _ = std::fs::write(&file, std::process::id().to_string());
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;

    #[test]
    fn the_second_press_closes_the_first() {
        let host = Host::new("toggle");
        assert!(!close_if_open("sheet", "--keys"));
        let runtime = host.path("/run/user/1001");
        std::fs::create_dir_all(&runtime).unwrap();
        host.set_env("XDG_RUNTIME_DIR", &runtime.to_string_lossy());
        host.program("kill", "");
        // None open: this one is noted
        assert!(!close_if_open("sheet", "--keys"));
        let pid = std::fs::read_to_string(runtime.join("sheet.pid")).unwrap();
        assert_eq!(pid, std::process::id().to_string());
        // Itself: not closed
        assert!(!close_if_open("sheet", "--keys"));
        // Another program with that flag: closed
        let mut open = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        // (its command line is empty until it has started)
        let cmdline = format!("/proc/{}/cmdline", open.id());
        while std::fs::read(&cmdline).unwrap().is_empty() {
            std::thread::yield_now();
        }
        std::fs::write(runtime.join("sheet.pid"), open.id().to_string()).unwrap();
        assert!(!close_if_open("sheet", "--other"));
        std::fs::write(runtime.join("sheet.pid"), open.id().to_string()).unwrap();
        assert!(close_if_open("sheet", "30"));
        assert_eq!(host.calls(), [format!("kill {}", open.id())]);
        // One that would not close: this one is noted
        host.program("kill", "exit 1");
        assert!(!close_if_open("sheet", "30"));
        open.kill().unwrap();
        open.wait().unwrap();
    }
}
