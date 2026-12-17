// Starting other programs from the apps, shared by the tour, Tools and
// Parental controls.

/// Starts a program without waiting for it (a browser, another app)
pub fn spawn(program: &str, args: &[&str]) {
    spawn_with(program, args, None);
}

/// The same, with one more environment variable for the program
pub fn spawn_with(program: &str, args: &[&str], env: Option<(&str, &str)>) {
    let mut command = crate::host::program(program);
    command.args(args);
    if let Some((key, value)) = env {
        command.env(key, value);
    }
    match command.spawn() {
        // Waited for aside, so that a program that ends before this window
        // does not stay in the process list as a zombie
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(error) => eprintln!("Could not start {program}: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::Host;

    #[test]
    fn starts_without_waiting() {
        let host = Host::new("process");
        host.program(
            "browser",
            "printf 'LANG=%s\\n' \"$LANG\" >> \"$ROOT/calls\"",
        );
        spawn_with(
            "browser",
            &["https://example.org"],
            Some(("LANG", "fr_FR.UTF-8")),
        );
        for _ in 0..500 {
            if host.calls().len() == 2 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(
            host.calls(),
            ["browser https://example.org", "LANG=fr_FR.UTF-8"]
        );
        // A program that is not there: nothing starts, nothing stops
        spawn("missing", &[]);
        assert_eq!(host.calls().len(), 2);
    }
}
