// .7z and .rar archives for Files (its patch, build_files/filemanager/
// patch.py, runs `sterenn-tools --extract ARCHIVE FOLDER`). The official
// 7-Zip extracts them, in a sandbox that only sees the archive's folder (read
// only, for the other parts of a split archive) and the new folder. Files
// writes the password on our input (an empty line without one), and reads
// "progress <percent>" lines, then "error <text>" when it fails, in the
// session's language. Exit 2: a password is needed, or was wrong (Files asks
// for one again); 1: any other failure. The new folder goes when it fails.

use crate::i18n::tr;
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const TEXTS: &[&str] = &[
    "Part of this archive is missing. Put all its parts in the same folder, then try again.",
    "This archive is damaged or incomplete.",
    "There is not enough space on the disk.",
    "This archive could not be extracted.",
];

const SEVEN_ZIP: &str = "/usr/libexec/sterenn-7zip/7zz";
const BWRAP: &str = "/usr/bin/bwrap";

/// `--extract ARCHIVE FOLDER`
pub fn command_line(options: &[String]) -> Option<i32> {
    let at = options.iter().position(|arg| arg == "--extract")?;
    match (options.get(at + 1), options.get(at + 2)) {
        (Some(archive), Some(folder)) => Some(run(Path::new(archive), Path::new(folder))),
        _ => {
            eprintln!("Usage: sterenn-tools --extract ARCHIVE FOLDER");
            Some(1)
        }
    }
}

/// Why 7-Zip failed, from what it wrote (it speaks English only)
#[derive(Clone, Copy, Debug, PartialEq)]
enum Failure {
    Password,
    MissingPart,
    Damaged,
    NoSpace,
    Other,
}

fn failure(errors: &str) -> Failure {
    // (an encrypted file whose data does not decrypt is, nearly always, a
    // wrong password: 7-Zip asks "Wrong password?")
    if errors.contains("Wrong password") {
        Failure::Password
    } else if errors.contains("Missing volume") {
        Failure::MissingPart
    } else if errors.contains("No space left") || errors.contains("not enough space") {
        Failure::NoSpace
    } else if [
        "Data Error",
        "CRC Failed",
        "Headers Error",
        "Unexpected end",
        "Cannot open the file as archive",
        "Is not archive",
    ]
    .iter()
    .any(|said| errors.contains(said))
    {
        Failure::Damaged
    } else {
        Failure::Other
    }
}

fn said(failure: Failure) -> &'static str {
    match failure {
        Failure::MissingPart => tr(TEXTS[0]),
        Failure::Damaged => tr(TEXTS[1]),
        Failure::NoSpace => tr(TEXTS[2]),
        Failure::Password | Failure::Other => tr(TEXTS[3]),
    }
}

/// The percentages in 7-Zip's progress output ("  42% 3 - photo.jpg", each
/// one rubbed out with backspaces before the next)
fn percents(output: &[u8]) -> Vec<u8> {
    output
        .split(|&byte| byte == b'\x08' || byte.is_ascii_whitespace())
        .filter_map(|word| word.strip_suffix(b"%"))
        .filter_map(|number| std::str::from_utf8(number).ok()?.parse::<u8>().ok())
        .filter(|&percent| percent <= 100)
        .collect()
}

/// 7-Zip in its sandbox: the archive's folder seen read only, the new folder
/// writable, nothing else of the home, no network
fn sandboxed(archive: &Path, folder: &Path) -> Command {
    let mut command = Command::new(BWRAP);
    command
        .args(["--unshare-all", "--die-with-parent", "--new-session"])
        .args(["--ro-bind", "/usr", "/usr"])
        .args(["--symlink", "usr/lib64", "/lib64"])
        .args(["--symlink", "usr/lib", "/lib"])
        .args(["--symlink", "usr/bin", "/bin"])
        .args(["--proc", "/proc", "--dev", "/dev", "--tmpfs", "/tmp"]);
    if let Some(parent) = archive.parent() {
        command.arg("--ro-bind").arg(parent).arg(parent);
    }
    command
        .arg("--bind")
        .arg(folder)
        .arg(folder)
        .arg("--chdir")
        .arg(folder)
        .args(["--setenv", "LANG", "C.UTF-8"])
        .args(["--", SEVEN_ZIP, "x", "-aoa", "-bsp1", "-bso0", "-bse2"])
        .arg(format!("-o{}", folder.display()))
        .arg("--")
        .arg(archive);
    command
}

fn run(archive: &Path, folder: &Path) -> i32 {
    let mut password = String::new();
    let _ = std::io::stdin().lock().read_line(&mut password);
    let (archive, folder) = match prepare(archive, folder) {
        Ok(paths) => paths,
        Err(error) => {
            eprintln!("{}: {error}", folder.display());
            println!("error {}", said(Failure::Other));
            return 1;
        }
    };
    let result = extract(&archive, &folder, password.trim_end_matches(['\r', '\n']));
    if result != Ok(()) {
        // (a wrong password leaves files that could not be decrypted)
        let _ = std::fs::remove_dir_all(&folder);
    }
    match result {
        Ok(()) => 0,
        Err(Failure::Password) => 2,
        Err(failure) => {
            println!("error {}", said(failure));
            1
        }
    }
}

/// The archive and the new folder, by their real paths (the sandbox shows
/// them there)
fn prepare(archive: &Path, folder: &Path) -> std::io::Result<(PathBuf, PathBuf)> {
    let archive = std::fs::canonicalize(archive)?;
    std::fs::create_dir(folder)?;
    Ok((archive, std::fs::canonicalize(folder)?))
}

fn extract(archive: &Path, folder: &Path, password: &str) -> Result<(), Failure> {
    let mut child = sandboxed(archive, folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| {
            eprintln!("{BWRAP}: {error}");
            Failure::Other
        })?;
    // Asked for only when the archive is encrypted; an empty line is a
    // wrong password, so 7-Zip never waits
    if let Some(mut input) = child.stdin.take() {
        let _ = writeln!(input, "{password}");
    }
    let mut errors = String::new();
    let reading = child.stderr.take().map(|mut stderr| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.read_to_string(&mut text);
            text
        })
    });
    if let Some(mut output) = child.stdout.take() {
        let mut buffer = [0u8; 4096];
        let mut last = None;
        while let Ok(read) = output.read(&mut buffer) {
            if read == 0 {
                break;
            }
            if let Some(&percent) = percents(&buffer[..read]).last()
                && last != Some(percent)
            {
                last = Some(percent);
                println!("progress {percent}");
                let _ = std::io::stdout().flush();
            }
        }
    }
    if let Some(reading) = reading {
        errors = reading.join().unwrap_or_default();
    }
    let status = child.wait().map_err(|_| Failure::Other)?;
    // 1: warnings only (data after the end of the archive...), all extracted
    if matches!(status.code(), Some(0 | 1)) {
        return Ok(());
    }
    eprint!("{errors}");
    Err(failure(&errors))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_told_apart() {
        let wrong = "ERROR: Data Error in encrypted file. Wrong password? : notes.txt";
        assert_eq!(failure(wrong), Failure::Password);
        assert_eq!(
            failure("ERROR: secret.7z\nCannot open encrypted archive. Wrong password?"),
            Failure::Password
        );
        assert_eq!(failure("ERROR: Wrong password : b.txt"), Failure::Password);
        assert_eq!(
            failure("ERROR: Missing volume : photos.part2.rar"),
            Failure::MissingPart
        );
        assert_eq!(failure("ERROR: CRC Failed : a.bin"), Failure::Damaged);
        assert_eq!(
            failure("ERROR: a.zip\nCannot open the file as archive"),
            Failure::Damaged
        );
        assert_eq!(
            failure("ERROR: a.bin : No space left on device"),
            Failure::NoSpace
        );
        assert_eq!(failure("ERROR: something new"), Failure::Other);
    }

    #[test]
    fn progress_read() {
        let output =
            b"  0%\x08\x08\x08\x08    \x08\x08\x08\x08 42% 3 - a.bin\x08\x08\x08 93% - b.bin";
        assert_eq!(percents(output), vec![0, 42, 93]);
        assert_eq!(percents(b"100%"), vec![100]);
        assert!(percents(b"Scanning 5 files, 300% of nothing: 12a%").is_empty());
    }

    #[test]
    fn sandbox_sees_the_archive_folder_and_the_new_one() {
        let command = sandboxed(
            Path::new("/home/a/Downloads/x.7z"),
            Path::new("/home/a/Downloads/x"),
        );
        let args: Vec<String> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let line = args.join(" ");
        assert!(line.contains("--ro-bind /home/a/Downloads /home/a/Downloads"));
        assert!(line.contains("--bind /home/a/Downloads/x /home/a/Downloads/x"));
        assert!(line.contains("--unshare-all"));
        assert!(line.ends_with("-o/home/a/Downloads/x -- /home/a/Downloads/x.7z"));
        // (the home itself is not in it)
        assert!(!args.iter().any(|arg| arg == "/home/a"));
    }
}
