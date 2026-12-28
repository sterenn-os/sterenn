// Parental controls: one program at a time, for what two of them must not do
// at once (a code checked, a request written). The lock is a file with rights
// for root alone, and waiting for it has a time limit.

use std::fs::{File, OpenOptions};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

/// The lock at `path`, until the file is dropped. None when another program
/// still holds it after `limit`, or when it cannot be opened.
pub(super) fn alone(path: &Path, limit: Duration) -> Option<File> {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    let lock = match open(path) {
        Ok(lock) => lock,
        Err(error) => {
            eprintln!("Could not open {}: {error}", path.display());
            return None;
        }
    };
    let started = Instant::now();
    while lock.try_lock().is_err() {
        if started.elapsed() >= limit {
            return None;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Some(lock)
}

/// The lock's file, with rights for root alone. An older one with wider
/// rights is replaced.
fn open(path: &Path) -> std::io::Result<File> {
    let open = || {
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)
    };
    let lock = open()?;
    if lock.metadata()?.permissions().mode() & 0o077 == 0 {
        return Ok(lock);
    }
    std::fs::remove_file(path)?;
    open()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time_with_a_limit() {
        let folder = std::env::temp_dir().join(format!("parental-alone-{}", std::process::id()));
        let path = folder.join("new/one.lock");
        let first = alone(&path, Duration::ZERO).expect("a free lock, its folder made");
        let mode = first.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        let limit = Duration::from_millis(50);
        let started = Instant::now();
        assert!(alone(&path, limit).is_none());
        assert!((limit..Duration::from_secs(5)).contains(&started.elapsed()));
        drop(first);
        assert!(alone(&path, Duration::ZERO).is_some());
        // (nothing to lock)
        assert!(alone(&folder, limit).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
