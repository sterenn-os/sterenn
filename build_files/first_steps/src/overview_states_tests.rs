// What The essentials' rows can say of the backup, the disk and the
// children, for the test that lays them out (tools_fits_tests.rs)

use super::*;

/// A disk of 512 GB with that much left
fn disk(free: u64) -> Option<Disk> {
    let total = 512_000_000_000;
    Some(Disk {
        total,
        used: total - free,
        free,
    })
}

/// The family's backup in each of its states, then what comes from the
/// Backups app, an almost full disk and the children's requests
pub fn facts() -> Vec<(String, Facts)> {
    let usual = Facts {
        disk: disk(214_000_000_000),
        ..Facts::default()
    };
    let mut all: Vec<(String, Facts)> = crate::tools_backup::states::families()
        .into_iter()
        .map(|(what, family)| {
            let facts = Facts {
                family,
                ..usual.clone()
            };
            (format!("backup, {what}"), facts)
        })
        .collect();
    let others = [
        (
            "backup, settings unreadable",
            Facts {
                lost: true,
                ..usual.clone()
            },
        ),
        (
            "backup, the Backups app",
            Facts {
                backup: Some(Backup::Last(23)),
                ..usual.clone()
            },
        ),
        (
            "an almost full disk, requests",
            Facts {
                disk: disk(23_000_000_000),
                requests: 12,
                ..usual
            },
        ),
    ];
    all.extend(others.map(|(what, facts)| (what.to_owned(), facts)));
    all
}
