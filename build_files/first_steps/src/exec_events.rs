// The kernel's process events ("proc connector", a netlink socket): the
// service of the parental controls hears of every program started on the
// computer as it starts, and checks those of the children at once, before
// they can open a window (parental_daemon.rs, watch_apps). Root only
// (CAP_NET_ADMIN). Only exec events are asked for (Linux 6.6 and later).
//
// Nothing waits on the service: when it is slow, or the socket's buffer is
// full, events are lost, and the check every 2 s finds those programs.

use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::FromRawFd;

// (no libc crate here: Linux's values)
const AF_NETLINK: i32 = 16;
const SOCK_DGRAM: i32 = 2;
const SOCK_CLOEXEC: i32 = 0o2_000_000;
const NETLINK_CONNECTOR: i32 = 11;
/// The process events' connector, and its multicast group
const CN_IDX_PROC: u32 = 1;
const CN_VAL_PROC: u32 = 1;
const NLMSG_DONE: u16 = 3;
const PROC_CN_MCAST_LISTEN: u32 = 1;
const PROC_EVENT_EXEC: u32 = 2;
/// struct nlmsghdr, then struct cn_msg
const NLMSG_HEADER: usize = 16;
const CN_MSG_HEADER: usize = 20;

#[repr(C)]
struct SockaddrNl {
    nl_family: u16,
    nl_pad: u16,
    nl_pid: u32,
    nl_groups: u32,
}

unsafe extern "C" {
    fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    fn bind(fd: i32, address: *const SockaddrNl, length: u32) -> i32;
}

/// The socket the exec events come from
pub fn listen() -> std::io::Result<File> {
    // SAFETY: socket() takes plain integers
    let fd = unsafe { socket(AF_NETLINK, SOCK_DGRAM | SOCK_CLOEXEC, NETLINK_CONNECTOR) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: a descriptor socket() just gave, owned by nothing else
    let mut file = unsafe { File::from_raw_fd(fd) };
    let address = SockaddrNl {
        nl_family: AF_NETLINK as u16,
        nl_pad: 0,
        // (the kernel picks the port)
        nl_pid: 0,
        nl_groups: CN_IDX_PROC,
    };
    // SAFETY: the address lives until bind() returns, its size is given
    let bound = unsafe { bind(fd, &address, std::mem::size_of::<SockaddrNl>() as u32) };
    if bound < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // (written to the kernel: an unconnected netlink socket sends there)
    file.write_all(&listen_message())?;
    Ok(file)
}

/// The message asking for the exec events: a netlink header, a connector
/// header, and struct proc_input (listen, exec events only)
fn listen_message() -> Vec<u8> {
    let length = NLMSG_HEADER + CN_MSG_HEADER + 8;
    let mut message = Vec::with_capacity(length);
    message.extend((length as u32).to_ne_bytes());
    message.extend(NLMSG_DONE.to_ne_bytes());
    message.extend(0u16.to_ne_bytes()); // flags
    message.extend(0u32.to_ne_bytes()); // sequence
    message.extend(0u32.to_ne_bytes()); // port
    message.extend(CN_IDX_PROC.to_ne_bytes());
    message.extend(CN_VAL_PROC.to_ne_bytes());
    message.extend(0u32.to_ne_bytes()); // sequence
    message.extend(0u32.to_ne_bytes()); // acknowledgement
    message.extend(8u16.to_ne_bytes()); // data length
    message.extend(0u16.to_ne_bytes()); // flags
    message.extend(PROC_CN_MCAST_LISTEN.to_ne_bytes());
    message.extend(PROC_EVENT_EXEC.to_ne_bytes());
    message
}

/// The processes that started a program, in what the socket gave
pub fn execs(data: &[u8]) -> Vec<u32> {
    let u32_at = |bytes: &[u8], at: usize| {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut pids = Vec::new();
    let mut rest = data;
    while let Some(length) = u32_at(rest, 0) {
        let length = length as usize;
        if length < NLMSG_HEADER || length > rest.len() {
            break;
        }
        let message = &rest[..length];
        // struct proc_event: what, cpu, timestamp (8 bytes), then for an
        // exec the process id and its thread group's
        let event = NLMSG_HEADER + CN_MSG_HEADER;
        if u32_at(message, event) == Some(PROC_EVENT_EXEC)
            && let Some(pid) = u32_at(message, event + 20)
            && pid > 0
        {
            pids.push(pid);
        }
        // (messages are aligned to 4 bytes)
        rest = rest.get(length.next_multiple_of(4)..).unwrap_or_default();
    }
    pids
}

/// Sends the id of each process that starts a program, until the receiver
/// is gone; returns at once when the kernel gives no events
pub fn forward(to: std::sync::mpsc::Sender<u32>) {
    let mut socket = match listen() {
        Ok(socket) => socket,
        Err(error) => {
            eprintln!("No process events ({error}): programs are checked every 2 s");
            return;
        }
    };
    let mut buffer = vec![0u8; 8192];
    loop {
        match socket.read(&mut buffer) {
            Ok(0) => return,
            Ok(read) => {
                for pid in execs(&buffer[..read]) {
                    if to.send(pid).is_err() {
                        return;
                    }
                }
            }
            // Events lost (ENOBUFS: the buffer was full), or interrupted:
            // the check every 2 s finds what was missed
            Err(error)
                if matches!(error.raw_os_error(), Some(105) | Some(4))
                    || error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(error) => {
                eprintln!("Process events ended ({error}): programs are checked every 2 s");
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message as the kernel writes it: an event of that kind for that
    /// process
    fn event(what: u32, pid: u32) -> Vec<u8> {
        let length = NLMSG_HEADER + CN_MSG_HEADER + 24;
        let mut message = Vec::new();
        message.extend((length as u32).to_ne_bytes());
        message.extend(NLMSG_DONE.to_ne_bytes());
        message.extend([0u8; 10]);
        message.extend(CN_IDX_PROC.to_ne_bytes());
        message.extend(CN_VAL_PROC.to_ne_bytes());
        message.extend([0u8; 8]);
        message.extend(24u16.to_ne_bytes());
        message.extend([0u8; 2]);
        message.extend(what.to_ne_bytes());
        message.extend(3u32.to_ne_bytes()); // cpu
        message.extend(123_456u64.to_ne_bytes()); // timestamp
        message.extend(pid.to_ne_bytes());
        message.extend(pid.to_ne_bytes());
        message
    }

    #[test]
    fn exec_events() {
        assert_eq!(execs(&event(PROC_EVENT_EXEC, 4242)), [4242]);
        // A fork (1) or an exit (0x80000000): not an exec
        assert!(execs(&event(1, 4242)).is_empty());
        assert!(execs(&event(0x8000_0000, 4242)).is_empty());
        // Two messages at once, and a cut one
        let mut two = event(PROC_EVENT_EXEC, 1);
        two.extend(event(PROC_EVENT_EXEC, 2));
        assert_eq!(execs(&two), [1, 2]);
        assert!(execs(&two[..10]).is_empty());
        assert!(execs(&[]).is_empty());
    }

    #[test]
    fn listen_request() {
        let message = listen_message();
        assert_eq!(message.len(), 44);
        assert_eq!(&message[..4], &44u32.to_ne_bytes());
        // Listen, exec events only
        assert_eq!(&message[36..40], &1u32.to_ne_bytes());
        assert_eq!(&message[40..44], &2u32.to_ne_bytes());
    }
}
