// The kernel's values and structures that core/ writes by hand (kernel.rs),
// against those of the libc crate, which core/ is built without.

use sterenn_core::kernel::*;

/// Each value, whatever type each side gives it
macro_rules! same_values {
    ($($name:ident),* $(,)?) => {
        $(assert_eq!($name as i64, libc::$name as i64, stringify!($name));)*
    };
}

/// The size of a structure, then the place of each field: ours, libc's
macro_rules! same_layout {
    ($ours:ident, $theirs:ident, $($our:ident = $their:ident),* $(,)?) => {
        assert_eq!(size_of::<$ours>(), size_of::<libc::$theirs>(), stringify!($theirs));
        $(assert_eq!(
            std::mem::offset_of!($ours, $our),
            std::mem::offset_of!(libc::$theirs, $their),
            stringify!($theirs.$their)
        );)*
    };
}

#[test]
#[allow(clippy::unnecessary_cast, reason = "libc has them in several types")]
fn values_are_the_systems() {
    same_values!(
        SIGKILL,
        SIGTERM,
        O_NOCTTY,
        O_NONBLOCK,
        O_NOFOLLOW,
        AT_FDCWD,
        RENAME_EXCHANGE,
        F_OFD_SETLK,
        F_WRLCK,
        IN_CLOEXEC,
        IN_NONBLOCK,
        IN_ATTRIB,
        IN_CLOSE_WRITE,
        IN_MOVED_TO,
        IN_CREATE,
        IN_DELETE,
        IN_DELETE_SELF,
        IN_Q_OVERFLOW,
        IN_IGNORED,
        IN_ONLYDIR,
        IN_DONT_FOLLOW,
        IN_EXCL_UNLINK,
        IN_ISDIR,
        POLLIN,
        AF_NETLINK,
        SOCK_DGRAM,
        SOCK_CLOEXEC,
        SOL_SOCKET,
        SO_PEERCRED,
        NETLINK_CONNECTOR,
        CN_IDX_PROC,
        CN_VAL_PROC,
        NLMSG_DONE,
        PROC_CN_MCAST_LISTEN,
        PROC_EVENT_EXEC,
    );
    // _IOW('f', 43, __u32) in linux/ext4.h, which libc does not name
    assert_eq!(EXT4_IOC_CHECKPOINT, libc::_IOW::<u32>(b'f' as u32, 43));
}

#[test]
fn structures_are_the_systems() {
    same_layout!(
        Flock,
        flock,
        kind = l_type,
        whence = l_whence,
        start = l_start,
        length = l_len,
        pid = l_pid,
    );
    same_layout!(PollFd, pollfd, fd = fd, events = events, revents = revents);
    same_layout!(Ucred, ucred, pid = pid, uid = uid, gid = gid);
    same_layout!(
        SockaddrNl,
        sockaddr_nl,
        family = nl_family,
        pid = nl_pid,
        groups = nl_groups,
    );
    assert_eq!(INOTIFY_EVENT, size_of::<libc::inotify_event>());
    assert_eq!(NLMSG_HEADER, size_of::<libc::nlmsghdr>());
}
