// What Sterenn OS's programs share that draws no window (crate sterenn_core,
// core/Cargo.toml): the translations, the parental controls' rules and
// applications, the family board, the backup's files, the downloads' lists,
// the missions' progress and a few helpers. No libcosmic here: the parental
// controls' service (parental_daemon.rs), which runs as root, is built
// from this crate alone.
//
// The apps' shared look and code are in sterenn_apps (lib.rs), which hands
// these modules on.

pub mod accounts;
pub mod accounts_seen;
pub mod acl;
pub mod backup_files;
pub mod calendar;
pub mod days;
pub mod downloads_browser_list;
pub mod downloads_list;
pub mod downloads_place;
pub mod downloads_torrent_gate;
pub mod downloads_torrent_list;
pub mod family_board;
pub mod family_messages;
pub mod host;
pub mod hours;
pub mod i18n;
pub mod kernel;
pub mod login_sessions;
pub mod missions_progress;
pub mod network;
pub mod notice;
pub mod os_release;
pub mod parental_apps;
pub mod parental_aside;
pub mod parental_browsers;
pub mod parental_code;
pub mod parental_days;
pub mod parental_files;
pub mod parental_ids;
pub mod parental_links;
pub mod parental_news;
pub mod parental_requests;
pub mod parental_rules;
pub mod parental_sites;
pub mod parental_usage;
pub mod parental_verdict;
pub mod process;
pub mod state_files;
pub mod units;
pub mod versions;
