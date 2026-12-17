// Downloads' torrents, the root side: the gate (sterenn-torrent-gate@.service,
// one request from its socket) learns from the kernel which account asks,
// checks the parental rule, then starts or stops that account's torrent
// service (sterenn-torrent@<uid>.service) and nothing else. The unit
// checks the rule again itself (--allowed). Run as root, so built from this
// crate alone (the program: torrent_gate.rs); the engine's side is in
// downloads_torrent_rpc.rs.

use crate::host;
use crate::parental_rules::Rules;
use serde_json::{Value, json};
use std::io::{BufRead, Read, Write};
use std::process::Stdio;

/// Who may fetch torrents, or save videos (downloads_video.rs)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permission {
    /// An account without parental rules
    Adult,
    /// A child a parent allowed
    Child,
    /// A child without it
    Off,
}

pub const SOCKET: &str = "/run/sterenn-torrent-gate.sock";
/// The uids of people's accounts (systemd's dynamic ones start after)
const PEOPLE: std::ops::Range<u32> = 1000..61184;
const NOBODY: u32 = 65534;
const SYSTEMCTL: &str = "/usr/bin/systemctl";

/// May this account download torrents: an adult always; a child once a
/// parent allowed it, never with "Only allowed sites" (its network rules
/// reject every other address); rules that cannot be read say no
pub fn permission(user: &str) -> Permission {
    decide(Rules::load(user).as_ref(), Rules::unreadable(user))
}

fn decide(rules: Option<&Rules>, unreadable: bool) -> Permission {
    match rules {
        None if unreadable => Permission::Off,
        None => Permission::Adult,
        Some(rules) if rules.torrents_allowed() => Permission::Child,
        Some(_) => Permission::Off,
    }
}

/// The name of a person's account, from its uid (getent: wherever the
/// computer's accounts come from)
fn user_name(uid: u32) -> Option<String> {
    if !PEOPLE.contains(&uid) || uid == NOBODY {
        return None;
    }
    let output = host::program("/usr/bin/getent")
        .args(["passwd", &uid.to_string()])
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    entry_name(&String::from_utf8(output.stdout).ok()?, uid)
}

/// The name in a passwd line, if the line is that uid's
fn entry_name(line: &str, uid: u32) -> Option<String> {
    let mut fields = line.trim_end().split(':');
    let name = fields.next()?;
    let same = fields.nth(1)?.parse::<u32>().ok()? == uid;
    (same && !name.is_empty()).then(|| name.to_owned())
}

/// struct ucred of <sys/socket.h>, what SO_PEERCRED fills
#[repr(C)]
struct Ucred {
    pid: i32,
    uid: u32,
    gid: u32,
}

// (SOL_SOCKET and SO_PEERCRED: Linux's values on x86_64 and aarch64)
const SOL_SOCKET: i32 = 1;
const SO_PEERCRED: i32 = 17;

unsafe extern "C" {
    fn getsockopt(fd: i32, level: i32, name: i32, value: *mut Ucred, length: *mut u32) -> i32;
}

/// The uid of the program at the other end of a socket
fn peer_uid(fd: i32) -> Option<u32> {
    let mut cred = Ucred {
        pid: 0,
        uid: u32::MAX,
        gid: 0,
    };
    let mut length = std::mem::size_of::<Ucred>() as u32;
    // SAFETY: getsockopt only fails on a descriptor that is not a socket;
    // cred is a ucred and length its size, as SO_PEERCRED expects
    let done = unsafe { getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &raw mut cred, &raw mut length) };
    (done == 0 && cred.uid != u32::MAX).then_some(cred.uid)
}

fn unit(uid: u32) -> String {
    format!("sterenn-torrent@{uid}.service")
}

fn systemctl(args: &[&str]) -> bool {
    host::program(SYSTEMCTL)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// sterenn-torrent-gate@.service: "start" or "stop", one JSON answer.
/// Descriptor 0 is the connection systemd passed (Accept=yes).
pub fn gate() -> i32 {
    serve(0, host::stdin(), &mut std::io::stdout())
}

fn serve(socket: i32, request: impl Read, out: &mut impl Write) -> i32 {
    let Some(uid) = peer_uid(socket) else {
        return 1;
    };
    let mut line = String::new();
    if std::io::BufReader::new(request.take(64))
        .read_line(&mut line)
        .is_err()
    {
        return 1;
    }
    let _ = writeln!(out, "{}", answer(uid, line.trim()));
    0
}

fn answer(uid: u32, request: &str) -> Value {
    match request {
        "start" => start(uid),
        "stop" => {
            systemctl(&["stop", "--no-block", &unit(uid)]);
            json!({ "ok": true })
        }
        _ => json!({ "ok": false, "error": "other" }),
    }
}

fn start(uid: u32) -> Value {
    let Some(user) = user_name(uid) else {
        return json!({ "ok": false, "error": "off" });
    };
    let permission = permission(&user);
    if permission == Permission::Off {
        eprintln!("Torrents: refused (parental rule)");
        return json!({ "ok": false, "error": "off" });
    }
    let unit = unit(uid);
    // A child's name lookups go to its own filter, at an address of its
    // own: the only one on this computer its service may reach besides the
    // system's resolver (the unit's address filter)
    if permission == Permission::Child {
        let address = crate::parental_sites::address(uid);
        let allowed = format!("IPAddressAllow=127.0.0.53 127.0.0.54 {address}");
        if !systemctl(&[
            "set-property",
            "--runtime",
            &unit,
            "IPAddressAllow=",
            &allowed,
        ]) {
            return json!({ "ok": false, "error": "failed" });
        }
    }
    if systemctl(&["start", &unit]) && systemctl(&["is-active", "--quiet", &unit]) {
        json!({ "ok": true })
    } else {
        eprintln!("Torrents: the account's service did not start");
        json!({ "ok": false, "error": "failed" })
    }
}

/// sterenn-torrent@.service's ExecCondition: 0 when the account may
/// download torrents
pub fn allowed(uid: Option<&str>) -> i32 {
    let user = uid.and_then(|uid| uid.parse().ok()).and_then(user_name);
    match user {
        Some(user) if permission(&user) != Permission::Off => 0,
        _ => 1,
    }
}

#[cfg(test)]
#[path = "downloads_torrent_gate_tests.rs"]
mod tests;
