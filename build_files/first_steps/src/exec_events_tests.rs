// The kernel's process events: what the service asks for, and the programs
// started that it reads from them.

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
    // Process 0 is no process
    assert!(execs(&event(PROC_EVENT_EXEC, 0)).is_empty());
    // A message shorter than its header ends the reading; one of a header
    // alone is passed over
    let header = |length: u32| {
        let mut message = length.to_ne_bytes().to_vec();
        message.resize(length.max(4) as usize, 0);
        message
    };
    let mut short = header(8);
    short.extend(event(PROC_EVENT_EXEC, 3));
    assert!(execs(&short).is_empty());
    let mut bare = header(16);
    bare.extend(event(PROC_EVENT_EXEC, 3));
    assert_eq!(execs(&bare), [3]);
}

/// Root may listen to the kernel's events. Older kernels refuse anyone
/// else, newer ones let them listen too. In a container the events stay in
/// the system's own network namespace, so the request is refused
#[test]
fn listens_with_the_right_to() {
    use std::io::ErrorKind;
    use std::os::unix::fs::MetadataExt;
    let root = std::fs::metadata("/proc/self").unwrap().uid() == 0;
    match listen() {
        Ok(_) => {}
        Err(error) if root => assert_eq!(error.kind(), ErrorKind::ConnectionRefused),
        Err(error) => assert!(
            matches!(
                error.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ConnectionRefused
            ),
            "{error}"
        ),
    }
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

/// A socket giving these reads, one each
struct Reads(std::collections::VecDeque<std::io::Result<Vec<u8>>>);

impl Read for Reads {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        match self.0.pop_front() {
            Some(Ok(bytes)) => {
                buffer[..bytes.len()].copy_from_slice(&bytes);
                Ok(bytes.len())
            }
            Some(Err(error)) => Err(error),
            None => Ok(0),
        }
    }
}

/// The programs started are passed on; events lost go unnoticed (the
/// check every 2 s finds them), any other failure ends it
#[test]
fn passes_the_programs_started_on() {
    use std::io::{Error, ErrorKind};
    let (to, from) = std::sync::mpsc::channel();
    let reads = Reads(
        [
            Ok(event(PROC_EVENT_EXEC, 10)),
            Err(Error::from_raw_os_error(105)),
            Err(Error::from_raw_os_error(4)),
            Err(Error::from(ErrorKind::Interrupted)),
            Ok(event(PROC_EVENT_EXEC, 11)),
            Err(Error::from(ErrorKind::PermissionDenied)),
            Ok(event(PROC_EVENT_EXEC, 12)),
        ]
        .into(),
    );
    forward_from(reads, &to);
    assert_eq!(from.try_iter().collect::<Vec<_>>(), [10, 11]);
    // The socket closed
    let reads = Reads([Ok(event(PROC_EVENT_EXEC, 13))].into());
    forward_from(reads, &to);
    assert_eq!(from.try_iter().collect::<Vec<_>>(), [13]);
    // No one listening any more
    drop(from);
    let reads = Reads(
        [
            Ok(event(PROC_EVENT_EXEC, 14)),
            Ok(event(PROC_EVENT_EXEC, 15)),
        ]
        .into(),
    );
    forward_from(reads, &to);
}
