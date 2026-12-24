// Notifications with words that are a person's (a site refused, the name of
// a file): /usr/libexec/sterenn-notify gets them on its standard input, as
// every account of the computer can read a program's arguments. Its other
// options and what it prints are notify-send's (notify.rs).

use std::io::Write;
use std::process::{Child, Command, Stdio};

pub const PROGRAM: &str = "/usr/libexec/sterenn-notify";

/// Starts the program, `command` having its options, and gives it the words
pub fn start(command: &mut Command, title: &str, body: &str) -> std::io::Result<Child> {
    let mut child = command.stdin(Stdio::piped()).spawn()?;
    if let Some(mut words) = child.stdin.take() {
        // (one that ended already has said why)
        let _ = words.write_all(format!("{}\n{body}", title.replace('\n', " ")).as_bytes());
    }
    Ok(child)
}

/// The title and the body, as `start` wrote them
pub fn words(text: &str) -> (&str, &str) {
    text.split_once('\n').unwrap_or((text, ""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;

    #[test]
    fn the_words_are_not_arguments() {
        let host = Host::new("notice");
        host.program("sterenn-notify", "cat > \"$ROOT/words\"; echo 7");
        let mut command = crate::host::program(PROGRAM);
        command.args(["--print-id"]).stdout(Stdio::piped());
        let child = start(&mut command, "Two\nlines", "a.example\nis blocked").unwrap();
        assert_eq!(child.wait_with_output().unwrap().stdout, b"7\n");
        assert_eq!(host.calls(), ["sterenn-notify --print-id"]);
        let text = std::fs::read_to_string(host.path("/words")).unwrap();
        assert_eq!(words(&text), ("Two lines", "a.example\nis blocked"));
        assert_eq!(words("Title"), ("Title", ""));
    }
}
