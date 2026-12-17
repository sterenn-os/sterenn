// Downloads' torrents, as root: the gate of sterenn-torrent-gate@.service
// (one request from its socket), and with --allowed UID the check of
// sterenn-torrent@.service before it starts (downloads_torrent_gate.rs).
// Built from core/ alone, like everything that runs as root.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(command(&args))
}

fn command(args: &[String]) -> u8 {
    let code = match args.first().map(String::as_str) {
        None => sterenn_core::downloads_torrent_gate::gate(),
        Some("--allowed") => {
            sterenn_core::downloads_torrent_gate::allowed(args.get(1).map(String::as_str))
        }
        Some(_) => 2,
    };
    u8::try_from(code).unwrap_or(1)
}

#[cfg(test)]
mod tests {
    use super::command;
    use sterenn_core::host::Host;

    #[test]
    fn its_requests() {
        let host = Host::new("torrent-gate");
        host.program("getent", "echo 'lea:x:1001:1001::/var/home/lea:/bin/bash'");
        let args = |args: &[&str]| args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>();
        assert_eq!(command(&args(&["--allowed", "1001"])), 0);
        assert_eq!(command(&args(&["--allowed", "1002"])), 1);
        assert_eq!(command(&args(&["--allowed"])), 1);
        assert_eq!(command(&args(&["--stop"])), 2);
    }
}
