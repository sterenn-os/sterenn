// Downloads' torrents, as root: the gate of sterenn-torrent-gate@.service
// (one request from its socket), and with --allowed UID the check of
// sterenn-torrent@.service before it starts (downloads_torrent_gate.rs).
// Built from core/ alone, like everything that runs as root.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        None => sterenn_core::downloads_torrent_gate::gate(),
        Some("--allowed") => {
            sterenn_core::downloads_torrent_gate::allowed(args.get(1).map(String::as_str))
        }
        Some(_) => 2,
    };
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}
