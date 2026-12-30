// The calls to the kernel and the C library that Rust's standard library
// does not have, with the values and structures of Linux's headers they
// take. core/ is built without the libc crate, so it declares them here.
// The downloads' engine has that crate: its tests compare the values and the
// structures (kernel_tests.rs), but for struct cn_msg, which libc does not
// have. Nothing compares the functions.

use std::ffi::{c_char, c_ulong, c_void};

// Stopping a program (signal.h)
pub const SIGKILL: i32 = 9;
pub const SIGTERM: i32 = 15;

// Opening a file (fcntl.h). O_NOFOLLOW has another value on ARM
pub const O_NOCTTY: i32 = 0o400;
pub const O_NONBLOCK: i32 = 0o4_000;
pub const O_NOFOLLOW: i32 = if cfg!(any(target_arch = "aarch64", target_arch = "arm")) {
    0o100_000
} else {
    0o400_000
};

// Exchanging two files, and locking one (fcntl.h, stdio.h)
pub const AT_FDCWD: i32 = -100;
pub const RENAME_EXCHANGE: u32 = 2;
pub const F_OFD_SETLK: i32 = 37;
pub const F_WRLCK: i16 = 1;
/// Empties ext4's journal: its writes go to their places (linux/ext4.h)
pub const EXT4_IOC_CHECKPOINT: c_ulong = 0x4004_662b;

/// struct flock, on 64-bit systems
#[repr(C)]
pub struct Flock {
    pub kind: i16,
    pub whence: i16,
    pub start: i64,
    pub length: i64,
    pub pid: i32,
}

// Watching folders (sys/inotify.h)
pub const IN_CLOEXEC: i32 = 0o2_000_000;
pub const IN_NONBLOCK: i32 = O_NONBLOCK;
pub const IN_ATTRIB: u32 = 0x4;
pub const IN_CLOSE_WRITE: u32 = 0x8;
pub const IN_MOVED_TO: u32 = 0x80;
pub const IN_CREATE: u32 = 0x100;
pub const IN_DELETE: u32 = 0x200;
pub const IN_DELETE_SELF: u32 = 0x400;
pub const IN_Q_OVERFLOW: u32 = 0x4000;
pub const IN_IGNORED: u32 = 0x8000;
pub const IN_ONLYDIR: u32 = 0x0100_0000;
pub const IN_DONT_FOLLOW: u32 = 0x0200_0000;
pub const IN_EXCL_UNLINK: u32 = 0x0400_0000;
pub const IN_ISDIR: u32 = 0x4000_0000;
/// The size of struct inotify_event, which the name follows
pub const INOTIFY_EVENT: usize = 16;

// Waiting for an event (poll.h)
pub const POLLIN: i16 = 1;

/// struct pollfd
#[repr(C)]
pub struct PollFd {
    pub fd: i32,
    pub events: i16,
    pub revents: i16,
}

// Sockets (sys/socket.h)
pub const AF_NETLINK: i32 = 16;
pub const SOCK_DGRAM: i32 = 2;
pub const SOCK_CLOEXEC: i32 = 0o2_000_000;
pub const SOL_SOCKET: i32 = 1;
pub const SO_PEERCRED: i32 = 17;

/// struct ucred: who is at the other end of a socket
#[repr(C)]
pub struct Ucred {
    pub pid: i32,
    pub uid: u32,
    pub gid: u32,
}

// The process events (linux/netlink.h, linux/connector.h, linux/cn_proc.h)
pub const NETLINK_CONNECTOR: i32 = 11;
/// The two numbers of their connector. The first is also its multicast group
pub const CN_IDX_PROC: u32 = 1;
pub const CN_VAL_PROC: u32 = 1;
pub const NLMSG_DONE: u16 = 3;
pub const PROC_CN_MCAST_LISTEN: u32 = 1;
pub const PROC_EVENT_EXEC: u32 = 2;
/// The sizes of struct nlmsghdr, then of struct cn_msg
pub const NLMSG_HEADER: usize = 16;
pub const CN_MSG_HEADER: usize = 20;

/// struct sockaddr_nl
#[repr(C)]
pub struct SockaddrNl {
    pub family: u16,
    pub pad: u16,
    pub pid: u32,
    pub groups: u32,
}

unsafe extern "C" {
    pub fn umask(mask: u32) -> u32;
    pub fn kill(pid: i32, signal: i32) -> i32;
    pub fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    pub fn lckpwdf() -> i32;
    pub fn ulckpwdf() -> i32;

    pub fn setxattr(
        path: *const c_char,
        name: *const c_char,
        value: *const c_void,
        size: usize,
        flags: i32,
    ) -> i32;
    pub fn getxattr(
        path: *const c_char,
        name: *const c_char,
        value: *mut c_void,
        size: usize,
    ) -> isize;
    pub fn renameat2(
        folder: i32,
        path: *const c_char,
        new_folder: i32,
        new_path: *const c_char,
        flags: u32,
    ) -> i32;
    pub fn syncfs(file: i32) -> i32;
    pub fn ioctl(file: i32, request: c_ulong, ...) -> i32;
    pub fn fcntl(file: i32, command: i32, ...) -> i32;

    pub fn inotify_init1(flags: i32) -> i32;
    pub fn inotify_add_watch(fd: i32, path: *const c_char, mask: u32) -> i32;
    pub fn inotify_rm_watch(fd: i32, wd: i32) -> i32;
    pub fn poll(fds: *mut PollFd, count: c_ulong, timeout: i32) -> i32;

    pub fn socket(domain: i32, kind: i32, protocol: i32) -> i32;
    pub fn bind(fd: i32, address: *const SockaddrNl, length: u32) -> i32;
    pub fn getsockopt(fd: i32, level: i32, name: i32, value: *mut Ucred, length: *mut u32) -> i32;
}
